//! Shared-secret / API-key AuthN.

use crate::SharedSecretLookup;
use anyhow::{anyhow, bail, Result};
use async_trait::async_trait;
use coop_domain::{DenialReason, Principal, PrincipalStatus, Role};
use http::header::{HeaderMap, AUTHORIZATION};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct ApiKeyDirectory {
    keys: HashMap<String, Principal>,
    /// Revoked credential tokens (PLAN_AUTH_TRUST revocation).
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
