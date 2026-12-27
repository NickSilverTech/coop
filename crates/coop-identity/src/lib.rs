//! AuthN infrastructure (shared secret / OAuth2 / OIDC / mTLS) over `coop-domain`.
//!
//! Clean Architecture split:
//! - Domain types & invariants live in `coop-domain` (`Principal`, `AssuranceLevel`, `Scope`).
//! - Ports (`SharedSecretLookup`, `MtlsLookup`) decouple AuthN from storage (`coop-store` or in-memory).
//! - Orchestrator (`IdentityAuth` in `auth.rs`) enforces precedence & conflict rules.
//! - Adapters (`directory.rs`, `jwt.rs`, `mtls.rs`) handle each credential mechanism.

mod auth;
mod directory;
mod jwt;
mod mtls;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

pub use auth::IdentityAuth;
pub use coop_domain::{
    AssuranceLevel, AuthenticationEvidence, AuthorizationDecision, AuthorizationRequest,
    AuthorizationVersion, DenialReason, IdentityProof, Principal, PrincipalStatus, Role, Scope,
    TrustScore,
};
pub use directory::ApiKeyDirectory;
pub use jwt::{JwtAuth, ValidatedJwt};
pub use mtls::MtlsDirectory;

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
