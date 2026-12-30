//! AuthN: mTLS → OIDC/OAuth2 JWT → shared secret.

use crate::providers::{api_key, bearer, is_jwt_bearer, ApiKeyDirectory, JwtAuth, MtlsDirectory};
use crate::{MtlsLookup, SharedSecretLookup};
use anyhow::{anyhow, bail, Result};
use coop_domain::{
    AssuranceLevel, AuthenticationEvidence, AuthorizationDecision, DenialReason, IdentityProof,
    Principal, Scope,
};
use http::HeaderMap;
use std::fmt;
use std::sync::Arc;

/// Typed authentication error returned by [`IdentityAuth::authorize_decision`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    Unauthenticated(String),
    Forbidden(String),
    Unavailable(String),
}

impl IdentityError {
    pub fn from_error(e: anyhow::Error) -> Self {
        let msg = e.to_string();
        let lower = msg.to_ascii_lowercase();
        if lower.contains("credential_invalid")
            || lower.contains("principal_disabled")
            || lower.contains("missing credentials")
            || lower.contains("invalid credentials")
            || lower.contains("unauthenticated")
            || lower.contains("untrusted mtls")
            || lower.contains("conflicting credentials")
            || lower.contains("jwt validation")
            || lower.contains("identity_mapping_missing")
        {
            Self::Unauthenticated(msg)
        } else if lower.contains("identity unavailable")
            || lower.contains("redis")
            || lower.contains("connection")
        {
            Self::Unavailable(msg)
        } else {
            Self::Forbidden(msg)
        }
    }
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unauthenticated(m) | Self::Forbidden(m) | Self::Unavailable(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for IdentityError {}

#[derive(Clone)]
pub struct IdentityAuth {
    keys: Arc<dyn SharedSecretLookup>,
    jwt: Option<JwtAuth>,
    mtls: Option<Arc<dyn MtlsLookup>>,
}

impl IdentityAuth {
    pub fn new(keys: ApiKeyDirectory, jwt: Option<JwtAuth>, mtls: Option<MtlsDirectory>) -> Self {
        Self {
            keys: Arc::new(keys),
            jwt,
            mtls: mtls.map(|m| Arc::new(m) as Arc<dyn MtlsLookup>),
        }
    }

    pub fn with_lookups(
        keys: Arc<dyn SharedSecretLookup>,
        jwt: Option<JwtAuth>,
        mtls: Option<Arc<dyn MtlsLookup>>,
    ) -> Self {
        Self { keys, jwt, mtls }
    }

    pub fn jwt_enabled(&self) -> bool {
        self.jwt.is_some()
    }

    pub fn mtls_enabled(&self) -> bool {
        self.mtls.is_some()
    }

    pub async fn authenticate(&self, headers: &HeaderMap) -> Result<(Principal, IdentityProof)> {
        // Reject client-forged proxy cert headers when mTLS AuthN is not enabled.
        if self.mtls.is_none() && MtlsDirectory::client_supplied_mtls_headers(headers) {
            bail!(
                "untrusted mtls proxy headers ({})",
                DenialReason::CredentialInvalid
            );
        }

        let mut candidates: Vec<(Principal, IdentityProof)> = Vec::new();

        if let Some(mtls) = &self.mtls {
            if let Some(subject) = MtlsDirectory::verified_subject(headers)? {
                let principal = mtls
                    .lookup_subject(&subject)
                    .await
                    .map_err(map_lookup_err)?
                    .ok_or_else(|| {
                        anyhow!(
                            "mTLS subject `{subject}` not registered ({})",
                            DenialReason::CredentialInvalid
                        )
                    })?;
                candidates.push((principal, IdentityProof::Mtls));
            }
        }

        let bearer_tok = bearer(headers);
        let mut jwt_consumed_bearer = false;
        if let (Some(jwt), Some(token)) = (&self.jwt, bearer_tok) {
            if is_jwt_bearer(token) {
                jwt_consumed_bearer = true;
                let validated = jwt.validate(token)?;
                let principal = self
                    .keys
                    .by_agent_id(&validated.subject)
                    .await
                    .map_err(map_lookup_err)?
                    .ok_or_else(|| {
                        anyhow!(
                            "JWT sub `{}` not in identity directory ({})",
                            validated.subject,
                            DenialReason::IdentityMappingMissing
                        )
                    })?;
                candidates.push((principal, validated.proof));
            }
        }

        // Resolve every presented shared-secret independently (Bearer opaque + X-API-Key).
        for token in [
            bearer_tok.filter(|_| !jwt_consumed_bearer),
            api_key(headers).filter(|t| bearer_tok != Some(*t)),
        ]
        .into_iter()
        .flatten()
        {
            let principal = self
                .keys
                .lookup(token)
                .await
                .map_err(map_lookup_err)?
                .ok_or_else(|| {
                    anyhow!("invalid credentials ({})", DenialReason::CredentialInvalid)
                })?;
            candidates.push((principal, IdentityProof::SharedSecret));
        }

        if candidates.is_empty() {
            bail!(
                "missing credentials (Bearer or X-API-Key) ({})",
                DenialReason::Unauthenticated
            );
        }
        let first_agent = &candidates[0].0.agent_id;
        if candidates.iter().any(|(p, _)| p.agent_id != *first_agent) {
            bail!(
                "conflicting credentials ({})",
                DenialReason::CredentialInvalid
            );
        }

        // Precedence when identities agree: mTLS → JWT → shared secret (insertion order).
        let (principal, proof) = candidates.into_iter().next().unwrap();
        if !principal.is_active() {
            bail!(
                "principal {} disabled ({})",
                principal.agent_id,
                DenialReason::PrincipalDisabled
            );
        }
        Ok((principal, proof))
    }

    pub async fn authenticate_and_authorize(
        &self,
        headers: &HeaderMap,
        scope: Scope,
    ) -> Result<(Principal, AssuranceLevel, IdentityProof)> {
        let (principal, proof) = self.authenticate(headers).await?;
        let assurance = principal.authorize_with_assurance(scope, proof)?;
        Ok((principal, assurance, proof))
    }

    /// AuthN + scope AuthZ as a shared [`AuthorizationDecision`].
    ///
    /// On AuthZ deny, still returns `Ok` with `decision.allowed == false` so callers can audit.
    pub async fn authorize_decision(
        &self,
        headers: &HeaderMap,
        scope: Scope,
    ) -> std::result::Result<
        (Principal, AuthenticationEvidence, AuthorizationDecision),
        IdentityError,
    > {
        let (principal, proof) = self
            .authenticate(headers)
            .await
            .map_err(IdentityError::from_error)?;
        let evidence = AuthenticationEvidence::from_proof(proof);
        let decision = principal.decide_scope(scope, proof);
        Ok((principal, evidence, decision))
    }
}

fn map_lookup_err(e: anyhow::Error) -> anyhow::Error {
    let s = e.to_string().to_ascii_lowercase();
    if s.contains("credential_invalid")
        || s.contains("principal_disabled")
        || s.contains("invalid credentials")
    {
        e
    } else {
        anyhow!("identity unavailable: {e}")
    }
}
