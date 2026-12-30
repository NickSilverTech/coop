//! AuthN infrastructure (shared secret / OAuth2 / OIDC / mTLS) over `coop-domain`.
//!
//! 3-layer Clean Architecture:
//! - `lib.rs`: Ports (`SharedSecretLookup`, `MtlsLookup`) & `AuthScheme`
//! - `auth.rs`: Use-case orchestrator (`IdentityAuth`)
//! - `providers.rs`: Credential adapters (`ApiKeyDirectory`, `MtlsDirectory`, `JwtAuth`)

mod auth;
mod providers;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

pub use auth::{IdentityAuth, IdentityError};
pub use coop_domain::{
    AssuranceLevel, AuthenticationEvidence, AuthorizationDecision, AuthorizationRequest,
    AuthorizationVersion, DenialReason, IdentityProof, Principal, PrincipalStatus, Role, Scope,
    TrustScore,
};
pub use providers::{ApiKeyDirectory, JwtAuth, MtlsDirectory, ValidatedJwt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthScheme {
    Bearer,
    ApiKey,
    OAuth2,
    OpenIdConnect,
    Mtls,
}

/// Port for resolving shared-secret tokens and mapping JWT `sub` → `Principal`.
#[async_trait]
pub trait SharedSecretLookup: Send + Sync {
    async fn lookup(&self, token: &str) -> Result<Option<Principal>>;

    /// Directory map by canonical agent / principal id (JWT `sub` → Principal).
    /// Token role claims must not invent authority — use this after JWT validation.
    async fn by_agent_id(&self, agent_id: &str) -> Result<Option<Principal>> {
        let _ = agent_id;
        Ok(None)
    }
}

/// Port for resolving verified mTLS client subjects / CNs → `Principal`.
#[async_trait]
pub trait MtlsLookup: Send + Sync {
    async fn lookup_subject(&self, subject_or_cn: &str) -> Result<Option<Principal>>;
}
