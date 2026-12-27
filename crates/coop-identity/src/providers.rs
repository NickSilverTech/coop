//! Credential adapters: API keys (`ApiKeyDirectory`), mTLS headers (`MtlsDirectory`), and JWT (`JwtAuth`).

use crate::{MtlsLookup, SharedSecretLookup};
use anyhow::{anyhow, bail, Result};
use async_trait::async_trait;
use coop_domain::{DenialReason, IdentityProof, Principal, PrincipalStatus, Role};
use http::header::{HeaderMap, AUTHORIZATION};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

// ── Shared HTTP Header Helpers ─────────────────────────────────────────

pub(crate) fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)?
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(crate) fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

pub(crate) fn api_key(headers: &HeaderMap) -> Option<&str> {
    headers.get("x-api-key")?.to_str().ok().map(str::trim)
}

// ── API Key Directory (in-memory SharedSecretLookup) ───────────────────

#[derive(Debug, Clone, Default)]
pub struct ApiKeyDirectory {
    keys: HashMap<String, Principal>,
    revoked: HashSet<String>,
}

fn demo_principal(agent_id: &str, role: Role, fleet_ids: &[&str]) -> Principal {
    Principal {
        agent_id: agent_id.into(),
        tenant_id: "shared".into(),
        roles: vec![role],
        fleet_ids: fleet_ids.iter().map(|s| (*s).into()).collect(),
        status: Default::default(),
        identity_revision: 0,
    }
}

impl ApiKeyDirectory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, key: impl Into<String>, principal: Principal) {
        self.keys.insert(key.into(), principal);
    }

    /// Demo API keys used for local/dev and Redis seed-if-empty.
    pub fn demo_entries() -> Vec<(String, Principal)> {
        vec![
            (
                "operator-demo-key".into(),
                demo_principal("operator", Role::Operator, &[]),
            ),
            (
                "reader-demo-key".into(),
                demo_principal("reader", Role::Reader, &[]),
            ),
            (
                "gateway-service-key".into(),
                demo_principal("coop-gateway", Role::Service, &["procurement"]),
            ),
            (
                "admin-demo-key".into(),
                demo_principal("coop-admin", Role::Admin, &[]),
            ),
        ]
    }

    pub fn demo() -> Self {
        Self {
            keys: Self::demo_entries().into_iter().collect(),
            revoked: HashSet::new(),
        }
    }

    pub fn lookup_key(&self, token: &str) -> Option<Principal> {
        self.keys.get(token).cloned()
    }

    /// Revoke a credential token (subsequent AuthN → credential_invalid).
    pub fn revoke_key(&mut self, token: impl Into<String>) {
        let token = token.into();
        self.keys.remove(&token);
        self.revoked.insert(token);
    }

    /// Disable a principal (all remaining keys for that agent_id fail AuthN).
    pub fn disable_principal(&mut self, agent_id: &str) {
        for p in self.keys.values_mut() {
            if p.agent_id == agent_id {
                p.status = PrincipalStatus::Disabled;
                p.identity_revision = p.identity_revision.saturating_add(1);
            }
        }
    }

    pub fn find_by_agent_id(&self, agent_id: &str) -> Option<Principal> {
        self.keys.values().find(|p| p.agent_id == agent_id).cloned()
    }

    pub fn authenticate(&self, headers: &HeaderMap) -> Result<Principal> {
        let token = bearer(headers)
            .or_else(|| api_key(headers))
            .ok_or_else(|| anyhow!("missing credentials (Bearer or X-API-Key)"))?;
        if self.revoked.contains(token) {
            bail!("invalid credentials ({})", DenialReason::CredentialInvalid);
        }
        let p = self
            .lookup_key(token)
            .ok_or_else(|| anyhow!("invalid credentials ({})", DenialReason::CredentialInvalid))?;
        if !p.is_active() {
            bail!(
                "principal {} disabled ({})",
                p.agent_id,
                DenialReason::PrincipalDisabled
            );
        }
        Ok(p)
    }
}

#[async_trait]
impl SharedSecretLookup for ApiKeyDirectory {
    async fn lookup(&self, token: &str) -> Result<Option<Principal>> {
        if self.revoked.contains(token) {
            bail!("invalid credentials ({})", DenialReason::CredentialInvalid);
        }
        Ok(self.lookup_key(token))
    }

    async fn by_agent_id(&self, agent_id: &str) -> Result<Option<Principal>> {
        Ok(self.find_by_agent_id(agent_id))
    }
}

// ── mTLS Proxy-Header Directory ────────────────────────────────────────

const SUBJECT_HEADERS: &[&str] = &[
    "x-ssl-client-s-dn",
    "x-ssl-client-dn",
    "x-forwarded-client-cert-dn",
    "x-client-cert-dn",
    "x-client-cert-subject",
];

#[derive(Debug, Clone, Default)]
pub struct MtlsDirectory {
    by_subject: HashMap<String, Principal>,
}

impl MtlsDirectory {
    pub fn register(&mut self, subject_or_cn: impl Into<String>, principal: Principal) {
        self.by_subject.insert(subject_or_cn.into(), principal);
    }

    /// Demo CN bindings for local/dev and Redis seed-if-empty.
    pub fn demo_entries() -> Vec<(String, Principal)> {
        let p = demo_principal("operator", Role::Operator, &[]);
        vec![
            ("operator.agents.local".into(), p.clone()),
            ("CN=operator.agents.local".into(), p),
        ]
    }

    pub fn demo() -> Self {
        Self {
            by_subject: Self::demo_entries().into_iter().collect(),
        }
    }

    /// True when the request carries proxy client-cert verify headers (possibly forged).
    pub fn client_supplied_mtls_headers(headers: &HeaderMap) -> bool {
        mtls_verified(headers) || mtls_subject(headers).is_some()
    }

    /// `Ok(None)` if headers do not indicate a verified client cert.
    /// `Ok(Some(subject))` when verified (CN preferred when DN present).
    pub fn verified_subject(headers: &HeaderMap) -> Result<Option<String>> {
        if !mtls_verified(headers) {
            return Ok(None);
        }
        let raw = mtls_subject(headers)
            .ok_or_else(|| anyhow!("mTLS verified but missing client subject header"))?;
        let cn = raw
            .split(',')
            .map(str::trim)
            .find_map(|p| p.strip_prefix("CN=").or_else(|| p.strip_prefix("cn=")))
            .map(str::trim)
            .unwrap_or(raw);
        Ok(Some(cn.to_string()))
    }
}

#[async_trait]
impl MtlsLookup for MtlsDirectory {
    async fn lookup_subject(&self, subject_or_cn: &str) -> Result<Option<Principal>> {
        Ok(self.by_subject.get(subject_or_cn).cloned())
    }
}

fn mtls_verified(headers: &HeaderMap) -> bool {
    [
        ("x-ssl-client-verify", "SUCCESS"),
        ("x-forwarded-tls-client-cert-verify", "SUCCESS"),
        ("x-client-cert-verified", "true"),
        ("x-client-cert-verified", "1"),
    ]
    .into_iter()
    .any(|(name, expected)| {
        header_str(headers, name).is_some_and(|v| v.eq_ignore_ascii_case(expected))
    })
}

fn mtls_subject(headers: &HeaderMap) -> Option<&str> {
    SUBJECT_HEADERS
        .iter()
        .find_map(|name| header_str(headers, name))
}

// ── OAuth2 / OIDC JWT Verifier ─────────────────────────────────────────

#[derive(Clone)]
pub struct JwtAuth {
    issuer: String,
    audience: String,
    keys: Vec<DecodingKey>,
    alg: Algorithm,
}

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    nonce: Option<String>,
    #[serde(default)]
    token_use: Option<String>,
    #[serde(default)]
    amr: Option<Vec<String>>,
    #[serde(default)]
    auth_time: Option<u64>,
    #[serde(default)]
    scope: Option<String>,
}

/// Validated JWT subject + proof (no Principal — map via Identity directory).
#[derive(Debug, Clone)]
pub struct ValidatedJwt {
    pub subject: String,
    pub proof: IdentityProof,
}

impl JwtAuth {
    /// HS256 JWT verifier.
    pub fn hs256(issuer: impl Into<String>, audience: impl Into<String>, secret: &[u8]) -> Self {
        Self {
            issuer: issuer.into(),
            audience: audience.into(),
            keys: vec![DecodingKey::from_secret(secret)],
            alg: Algorithm::HS256,
        }
    }

    /// Validate signature / iss / aud / exp. Does **not** invent roles from claims.
    pub fn validate(&self, token: &str) -> Result<ValidatedJwt> {
        let mut validation = Validation::new(self.alg);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.audience]);

        let mut last_err = None;
        for key in &self.keys {
            match decode::<Claims>(token, key, &validation) {
                Ok(data) => {
                    return Ok(ValidatedJwt {
                        proof: classify_proof(&data.claims),
                        subject: data.claims.sub,
                    });
                }
                Err(e) => last_err = Some(e),
            }
        }
        bail!(
            "JWT validation failed: {}",
            last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no keys".into())
        )
    }
}

fn classify_proof(claims: &Claims) -> IdentityProof {
    let oidc = claims.token_use.as_deref() == Some("id_token")
        || claims.nonce.is_some()
        || claims.auth_time.is_some()
        || claims.amr.is_some()
        || claims
            .scope
            .as_deref()
            .is_some_and(|s| s.split_whitespace().any(|t| t == "openid"));
    if oidc {
        IdentityProof::OpenIdConnect
    } else {
        IdentityProof::OAuth2
    }
}

pub(crate) fn is_jwt_bearer(token: &str) -> bool {
    let mut parts = token.split('.');
    parts.next().is_some()
        && parts.next().is_some()
        && parts.next().is_some()
        && parts.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{encode, EncodingKey, Header};

    #[derive(serde::Serialize)]
    struct TestClaims {
        sub: String,
        iss: String,
        aud: String,
        exp: usize,
    }

    #[test]
    fn rejects_wrong_audience() {
        let auth = JwtAuth::hs256("https://issuer.test", "coop-gateway", b"secret");
        let claims = TestClaims {
            sub: "agent-a".into(),
            iss: "https://issuer.test".into(),
            aud: "wrong-aud".into(),
            exp: usize::MAX / 2,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(b"secret"),
        )
        .unwrap();
        let err = auth.validate(&token).unwrap_err().to_string();
        assert!(
            err.to_ascii_lowercase().contains("aud")
                || err.to_ascii_lowercase().contains("audience")
                || err.contains("JWT validation failed"),
            "err={err}"
        );
    }

    #[test]
    fn accepts_matching_audience() {
        let auth = JwtAuth::hs256("https://issuer.test", "coop-gateway", b"secret");
        let claims = TestClaims {
            sub: "agent-a".into(),
            iss: "https://issuer.test".into(),
            aud: "coop-gateway".into(),
            exp: usize::MAX / 2,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(b"secret"),
        )
        .unwrap();
        let v = auth.validate(&token).unwrap();
        assert_eq!(v.subject, "agent-a");
    }
}
