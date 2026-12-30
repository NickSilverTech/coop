//! Coop auth domain — RBAC scopes/roles, assurance proof levels, and authorization decisions.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

// ── RBAC (scopes, roles, principal) ────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scope {
    #[serde(rename = "agent:read")]
    AgentRead,
    #[serde(rename = "task:read")]
    TaskRead,
    #[serde(rename = "message:read")]
    MessageRead,
    #[serde(rename = "agent:consult")]
    AgentConsult,
    #[serde(rename = "task:create")]
    TaskCreate,
    #[serde(rename = "task:execute")]
    TaskExecute,
    #[serde(rename = "tool:invoke")]
    ToolInvoke,
    #[serde(rename = "agent:register")]
    AgentRegister,
    #[serde(rename = "agent:delete")]
    AgentDelete,
    #[serde(rename = "policy:write")]
    PolicyWrite,
    #[serde(rename = "audit:read")]
    AuditRead,
    #[serde(rename = "fleet:read")]
    FleetRead,
    #[serde(rename = "fleet:create")]
    FleetCreate,
    #[serde(rename = "fleet:manage")]
    FleetManage,
    #[serde(rename = "fleet:member.manage")]
    FleetMemberManage,
    #[serde(rename = "fleet:run.start")]
    FleetRunStart,
    #[serde(rename = "fleet:run.signal")]
    FleetRunSignal,
    #[serde(rename = "fleet:run.read")]
    FleetRunRead,
}

const READ: &[Scope] = &[
    Scope::AgentRead,
    Scope::TaskRead,
    Scope::MessageRead,
    Scope::FleetRead,
    Scope::FleetRunRead,
];
const CONSULT: &[Scope] = &[Scope::AgentConsult];
const ACT: &[Scope] = &[
    Scope::TaskCreate,
    Scope::TaskExecute,
    Scope::ToolInvoke,
    Scope::FleetRunStart,
    Scope::FleetRunSignal,
];
const ADMIN: &[Scope] = &[
    Scope::AgentRegister,
    Scope::AgentDelete,
    Scope::PolicyWrite,
    Scope::AuditRead,
    Scope::FleetCreate,
    Scope::FleetManage,
    Scope::FleetMemberManage,
    Scope::FleetRead,
    Scope::FleetRunRead,
];

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AgentRead => "agent:read",
            Self::TaskRead => "task:read",
            Self::MessageRead => "message:read",
            Self::AgentConsult => "agent:consult",
            Self::TaskCreate => "task:create",
            Self::TaskExecute => "task:execute",
            Self::ToolInvoke => "tool:invoke",
            Self::AgentRegister => "agent:register",
            Self::AgentDelete => "agent:delete",
            Self::PolicyWrite => "policy:write",
            Self::AuditRead => "audit:read",
            Self::FleetRead => "fleet:read",
            Self::FleetCreate => "fleet:create",
            Self::FleetManage => "fleet:manage",
            Self::FleetMemberManage => "fleet:member.manage",
            Self::FleetRunStart => "fleet:run.start",
            Self::FleetRunSignal => "fleet:run.signal",
            Self::FleetRunRead => "fleet:run.read",
        }
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Reader,
    Contributor,
    Operator,
    Admin,
    Service,
}

impl Role {
    pub fn grants(self, scope: Scope) -> bool {
        match self {
            Self::Reader => READ.contains(&scope),
            Self::Contributor => READ.contains(&scope) || CONSULT.contains(&scope),
            Self::Operator => {
                READ.contains(&scope) || CONSULT.contains(&scope) || ACT.contains(&scope)
            }
            Self::Admin => ADMIN.contains(&scope),
            // Service may register agents / manage fleets, but not Identity policy
            // (principal create / API key mint) — PLAN_IDENTITY_PROVISION.
            Self::Service => {
                READ.contains(&scope)
                    || CONSULT.contains(&scope)
                    || ACT.contains(&scope)
                    || (ADMIN.contains(&scope) && scope != Scope::PolicyWrite)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalStatus {
    #[default]
    Active,
    Disabled,
}

impl PrincipalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Principal {
    /// Directory principal id (AuthN subject / Redis key). Never taken from request bodies.
    pub agent_id: String,
    pub tenant_id: String,
    pub roles: Vec<Role>,
    /// Explicit fleet allow-list for scoped Service/Admin grants (PLAN_AUTH_TRUST).
    /// Empty = no fleet bypass (membership required). Never treat role alone as all-fleets.
    #[serde(default)]
    pub fleet_ids: Vec<String>,
    #[serde(default)]
    pub status: PrincipalStatus,
    /// Bumped when identity grants / status change (AuthZ freshness).
    #[serde(default)]
    pub identity_revision: u64,
}

impl Principal {
    pub fn is_active(&self) -> bool {
        self.status.is_active()
    }

    pub fn is_admin(&self) -> bool {
        self.is_active() && self.roles.contains(&Role::Admin)
    }

    pub fn is_service_or_admin(&self) -> bool {
        self.roles
            .iter()
            .any(|r| matches!(r, Role::Service | Role::Admin))
    }

    /// Optional canonical agent mapping (PLAN_AUTH_TRUST). Empty id ⇒ unbound (human Admin).
    pub fn mapped_agent_id(&self) -> Option<&str> {
        if !self.is_active() {
            return None;
        }
        (!self.agent_id.is_empty()).then_some(self.agent_id.as_str())
    }

    /// Active Admins have global fleet access; Services require an explicit `fleet_ids` grant.
    pub fn has_fleet_scope(&self, fleet_id: &str) -> bool {
        self.is_admin()
            || (self.is_service_or_admin() && self.fleet_ids.iter().any(|id| id == fleet_id))
    }

    /// Authorize against a resolved [`Scope`] (skill→scope mapping lives in Registry).
    pub fn authorize(&self, scope: Scope) -> Result<Scope> {
        if self.roles.iter().any(|r| r.grants(scope)) {
            Ok(scope)
        } else {
            bail!(
                "principal {} (roles {:?}) lacks `{scope}`",
                self.agent_id,
                self.roles
            )
        }
    }
}

// ── Authorization contract & decisions ─────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthenticationEvidence {
    pub method: IdentityProof,
    pub assurance: AssuranceLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_id: Option<String>,
}

impl AuthenticationEvidence {
    pub fn from_proof(method: IdentityProof) -> Self {
        Self {
            assurance: AssuranceLevel::from_proof(method),
            method,
            issuer: None,
            credential_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationRequest {
    pub principal_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fleet_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_agent_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DenialReason {
    Unauthenticated,
    PrincipalDisabled,
    CredentialInvalid,
    IdentityMappingMissing,
    PermissionDenied,
    AssuranceInsufficient,
    FleetNotFound,
    FleetSuspended,
    NotFleetMember,
    TargetNotFleetMember,
    StaleAuthorizationState,
}

impl DenialReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unauthenticated => "unauthenticated",
            Self::PrincipalDisabled => "principal_disabled",
            Self::CredentialInvalid => "credential_invalid",
            Self::IdentityMappingMissing => "identity_mapping_missing",
            Self::PermissionDenied => "permission_denied",
            Self::AssuranceInsufficient => "assurance_insufficient",
            Self::FleetNotFound => "fleet_not_found",
            Self::FleetSuspended => "fleet_suspended",
            Self::NotFleetMember => "not_fleet_member",
            Self::TargetNotFleetMember => "target_not_fleet_member",
            Self::StaleAuthorizationState => "stale_authorization_state",
        }
    }
}

impl std::fmt::Display for DenialReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationDecision {
    pub allowed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<DenialReason>,
    pub principal_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fleet_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fleet_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_revision: Option<u64>,
    pub assurance: AssuranceLevel,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions_checked: Vec<String>,
}

/// Dual revocation domains (Identity + Fleet) for AuthZ freshness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AuthorizationVersion {
    pub identity_revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fleet_revision: Option<u64>,
}

impl AuthorizationDecision {
    fn new(
        allowed: bool,
        reason: Option<DenialReason>,
        principal_id: impl Into<String>,
        agent_id: Option<String>,
        assurance: AssuranceLevel,
        permissions_checked: Vec<String>,
    ) -> Self {
        Self {
            allowed,
            reason,
            principal_id: principal_id.into(),
            agent_id,
            fleet_id: None,
            fleet_revision: None,
            identity_revision: None,
            assurance,
            permissions_checked,
        }
    }

    pub fn allow(
        principal_id: impl Into<String>,
        agent_id: Option<String>,
        assurance: AssuranceLevel,
        permissions_checked: Vec<String>,
    ) -> Self {
        Self::new(
            true,
            None,
            principal_id,
            agent_id,
            assurance,
            permissions_checked,
        )
    }

    pub fn deny(
        principal_id: impl Into<String>,
        agent_id: Option<String>,
        assurance: AssuranceLevel,
        reason: DenialReason,
        permissions_checked: Vec<String>,
    ) -> Self {
        Self::new(
            false,
            Some(reason),
            principal_id,
            agent_id,
            assurance,
            permissions_checked,
        )
    }

    pub fn with_identity_revision(mut self, rev: u64) -> Self {
        self.identity_revision = Some(rev);
        self
    }

    pub fn with_fleet(mut self, fleet_id: impl Into<String>, revision: u64) -> Self {
        self.fleet_id = Some(fleet_id.into());
        self.fleet_revision = Some(revision);
        self
    }
}

// ── Assurance levels & policy evaluation ───────────────────────────────────

/// How strongly the caller proved their identity. Never derived from roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssuranceLevel {
    Low = 1,
    Medium = 2,
    High = 3,
}

impl AssuranceLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    /// AuthN method → assurance. Roles never raise this.
    pub fn from_proof(proof: IdentityProof) -> Self {
        match proof {
            IdentityProof::SharedSecret => Self::Low,
            IdentityProof::OAuth2 | IdentityProof::OpenIdConnect => Self::Medium,
            IdentityProof::Mtls => Self::High,
        }
    }
}

impl std::fmt::Display for AssuranceLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Deprecated wire alias for [`AssuranceLevel`]. Prefer `assurance` in new code.
/// Kept so `coop_trust.band` and `/whoami` stay stable.
pub type TrustScore = AssuranceLevel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityProof {
    SharedSecret,
    OAuth2,
    OpenIdConnect,
    Mtls,
}

impl IdentityProof {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SharedSecret => "shared_secret",
            Self::OAuth2 => "oauth2",
            Self::OpenIdConnect => "openid_connect",
            Self::Mtls => "mtls",
        }
    }
}

impl std::fmt::Display for IdentityProof {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Scope {
    /// Minimum assurance required for this permission (independent of roles).
    ///
    /// Admin / fleet-manage ops require High (OIDC/mTLS). Local demos may set
    /// `COOP_DEV_ASSURANCE_RELAX=1` so SharedSecret Service/Admin still passes.
    pub fn min_assurance(self) -> AssuranceLevel {
        match self {
            Self::AgentRegister
            | Self::AgentDelete
            | Self::PolicyWrite
            | Self::FleetCreate
            | Self::FleetManage
            | Self::FleetMemberManage => AssuranceLevel::High,
            Self::FleetRead | Self::FleetRunStart | Self::FleetRunSignal | Self::FleetRunRead => {
                AssuranceLevel::Medium
            }
            _ => AssuranceLevel::Low,
        }
    }
}

/// When `COOP_DEV_ASSURANCE_RELAX=1`, SharedSecret Service/Admin may satisfy High mins (local only).
pub fn assurance_relax_enabled() -> bool {
    matches!(
        std::env::var("COOP_DEV_ASSURANCE_RELAX")
            .ok()
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes"
    )
}

impl Principal {
    /// Assurance from AuthN proof only — roles never raise this.
    pub fn assurance(&self, proof: IdentityProof) -> AssuranceLevel {
        let _ = self;
        AssuranceLevel::from_proof(proof)
    }

    /// Permission ∧ assurance ≥ min. Returns assurance on allow.
    pub fn authorize_with_assurance(
        &self,
        scope: Scope,
        proof: IdentityProof,
    ) -> anyhow::Result<AssuranceLevel> {
        let decision = self.decide_scope(scope, proof);
        if decision.allowed {
            return Ok(decision.assurance);
        }
        let reason = decision.reason.unwrap_or(DenialReason::PermissionDenied);
        match reason {
            DenialReason::AssuranceInsufficient => anyhow::bail!(
                "principal {} assurance {} below {:?} for `{scope}` ({reason})",
                self.agent_id,
                decision.assurance,
                scope.min_assurance()
            ),
            _ => anyhow::bail!(
                "principal {} (roles {:?}) lacks `{scope}` ({reason})",
                self.agent_id,
                self.roles
            ),
        }
    }

    /// `COOP_DEV_ASSURANCE_RELAX=1`: Service/Admin may satisfy High; any role may satisfy Medium.
    fn assurance_relax_allows(&self, min: AssuranceLevel) -> bool {
        if !assurance_relax_enabled() {
            return false;
        }
        match min {
            AssuranceLevel::High => self.is_service_or_admin(),
            AssuranceLevel::Medium | AssuranceLevel::Low => true,
        }
    }

    /// Compose a shared [`AuthorizationDecision`] for a scope (no fleet check).
    pub fn decide_scope(&self, scope: Scope, proof: IdentityProof) -> AuthorizationDecision {
        let assurance = self.assurance(proof);
        let permissions_checked = vec![scope.as_str().to_string()];
        let agent_id = self.mapped_agent_id().map(str::to_string);
        if self.authorize(scope).is_err() {
            return AuthorizationDecision::deny(
                self.agent_id.clone(),
                agent_id,
                assurance,
                DenialReason::PermissionDenied,
                permissions_checked,
            )
            .with_identity_revision(self.identity_revision);
        }
        let min = scope.min_assurance();
        if !self.is_admin() && assurance < min && !self.assurance_relax_allows(min) {
            return AuthorizationDecision::deny(
                self.agent_id.clone(),
                agent_id,
                assurance,
                DenialReason::AssuranceInsufficient,
                permissions_checked,
            )
            .with_identity_revision(self.identity_revision);
        }
        AuthorizationDecision::allow(
            self.agent_id.clone(),
            agent_id,
            assurance,
            permissions_checked,
        )
        .with_identity_revision(self.identity_revision)
    }

    /// Build a shared [`AuthorizationRequest`] for Hub composition.
    pub fn authorization_request(
        &self,
        action: impl Into<String>,
        scope: Option<Scope>,
        fleet_id: Option<String>,
        target_agent_id: Option<String>,
    ) -> AuthorizationRequest {
        AuthorizationRequest {
            principal_id: self.agent_id.clone(),
            agent_id: self.mapped_agent_id().map(str::to_string),
            action: action.into(),
            scope,
            fleet_id,
            target_agent_id,
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn roles_do_not_raise_assurance() {
        let admin = Principal {
            agent_id: "a".into(),
            tenant_id: "t".into(),
            roles: vec![Role::Admin],
            fleet_ids: vec![],
            status: Default::default(),
            identity_revision: 0,
        };
        assert_eq!(
            admin.assurance(IdentityProof::SharedSecret),
            AssuranceLevel::Low
        );
        let reader = Principal {
            agent_id: "r".into(),
            tenant_id: "t".into(),
            roles: vec![Role::Reader],
            fleet_ids: vec![],
            status: Default::default(),
            identity_revision: 0,
        };
        assert_eq!(reader.assurance(IdentityProof::Mtls), AssuranceLevel::High);
        assert!(reader.authorize(Scope::FleetManage).is_err());
    }

    #[test]
    fn proof_does_not_raise_authority() {
        let reader = Principal {
            agent_id: "r".into(),
            tenant_id: "t".into(),
            roles: vec![Role::Reader],
            fleet_ids: vec![],
            status: Default::default(),
            identity_revision: 0,
        };
        assert_eq!(reader.assurance(IdentityProof::Mtls), AssuranceLevel::High);
        assert!(reader
            .authorize_with_assurance(Scope::FleetManage, IdentityProof::Mtls)
            .is_err());
    }

    #[test]
    fn shared_secret_service_denied_high_without_relax() {
        let service = Principal {
            agent_id: "gw".into(),
            tenant_id: "shared".into(),
            roles: vec![Role::Service],
            fleet_ids: vec!["procurement".into()],
            status: Default::default(),
            identity_revision: 0,
        };
        assert_eq!(
            service.assurance(IdentityProof::SharedSecret),
            AssuranceLevel::Low
        );
        // Without COOP_DEV_ASSURANCE_RELAX, High mins require mTLS/OIDC.
        let err = service
            .authorize_with_assurance(Scope::AgentRegister, IdentityProof::SharedSecret)
            .unwrap_err()
            .to_string();
        assert!(err.contains("assurance_insufficient") || err.contains("below"));
        assert!(service
            .authorize_with_assurance(Scope::AgentRegister, IdentityProof::Mtls)
            .is_ok());
    }

    #[test]
    fn decide_scope_single_source_of_truth() {
        let reader = Principal {
            agent_id: "r".into(),
            tenant_id: "t".into(),
            roles: vec![Role::Reader],
            fleet_ids: vec![],
            status: Default::default(),
            identity_revision: 7,
        };
        let denied = reader.decide_scope(Scope::FleetManage, IdentityProof::Mtls);
        assert!(!denied.allowed);
        assert_eq!(denied.reason, Some(DenialReason::PermissionDenied));
        assert_eq!(denied.identity_revision, Some(7));

        let allowed = reader.decide_scope(Scope::AgentRead, IdentityProof::SharedSecret);
        assert!(allowed.allowed);
        assert_eq!(allowed.reason, None);
        assert_eq!(allowed.assurance, AssuranceLevel::Low);
        assert_eq!(allowed.identity_revision, Some(7));
    }
}
