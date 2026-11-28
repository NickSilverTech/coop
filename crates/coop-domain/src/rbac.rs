//! Fine-grained RBAC — independent scopes; four names are **presets**, not a ladder.
//!
//! - [`Scope`] — `resource:verb` capability (combine freely; none implies another)
//! - [`ScopePreset`] — Read / Consult / Act / Admin bundles of scopes
//! - [`Role`] — preset role → union of scopes (**Admin does not include Act**)
//! - Skills map to a required [`Scope`]; unknown skill → deny
//!
//! AuthZ lives in the hub: [`Principal::authorize`].

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// Fine-grained capability. Serde wire form is `resource:verb`.
///
/// Scopes are independent — holding `Admin` preset scopes does **not** grant Act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scope {
    #[serde(rename = "agent:read")]
    AgentRead,
    #[serde(rename = "agent:consult")]
    AgentConsult,
    #[serde(rename = "agent:discover")]
    AgentDiscover,
    #[serde(rename = "agent:register")]
    AgentRegister,
    #[serde(rename = "agent:delete")]
    AgentDelete,
    #[serde(rename = "task:read")]
    TaskRead,
    #[serde(rename = "task:create")]
    TaskCreate,
    #[serde(rename = "task:execute")]
    TaskExecute,
    #[serde(rename = "task:propose")]
    TaskPropose,
    #[serde(rename = "task:approve")]
    TaskApprove,
    #[serde(rename = "message:read")]
    MessageRead,
    /// Hub agent↔agent `message/send` (e.g. skill `peer.message`).
    #[serde(rename = "message:send")]
    MessageSend,
    #[serde(rename = "tool:invoke")]
    ToolInvoke,
    #[serde(rename = "policy:write")]
    PolicyWrite,
    #[serde(rename = "audit:read")]
    AuditRead,
    #[serde(rename = "delegate")]
    Delegate,
    #[serde(rename = "subscribe")]
    Subscribe,
    #[serde(rename = "secrets:read")]
    SecretsRead,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::AgentRead => "agent:read",
            Scope::AgentConsult => "agent:consult",
            Scope::AgentDiscover => "agent:discover",
            Scope::AgentRegister => "agent:register",
            Scope::AgentDelete => "agent:delete",
            Scope::TaskRead => "task:read",
            Scope::TaskCreate => "task:create",
            Scope::TaskExecute => "task:execute",
            Scope::TaskPropose => "task:propose",
            Scope::TaskApprove => "task:approve",
            Scope::MessageRead => "message:read",
            Scope::MessageSend => "message:send",
            Scope::ToolInvoke => "tool:invoke",
            Scope::PolicyWrite => "policy:write",
            Scope::AuditRead => "audit:read",
            Scope::Delegate => "delegate",
            Scope::Subscribe => "subscribe",
            Scope::SecretsRead => "secrets:read",
        }
    }

    /// Required scope for a skill. Unknown skill → deny.
    pub fn required_for_skill(skill: &str) -> Result<Self> {
        let s = skill.trim();
        Ok(match s {
            // Data / workflow skills → A2A Task lifecycle scopes.
            "supplier.read" => Scope::TaskRead,
            "negotiate" | "investigate" => Scope::TaskExecute,
            // Hub agent↔agent messaging (not a Lindle "task" verb).
            "peer.message" => Scope::MessageSend,
            "agent.discover" | "discover" => Scope::AgentDiscover,
            "agent.register" => Scope::AgentRegister,
            "agent.delete" => Scope::AgentDelete,
            "task.propose" | "propose" => Scope::TaskPropose,
            "task.approve" | "approve" => Scope::TaskApprove,
            "delegate" => Scope::Delegate,
            "subscribe" | "stream" => Scope::Subscribe,
            "audit.read" => Scope::AuditRead,
            "secrets.read" => Scope::SecretsRead,
            "policy.write" => Scope::PolicyWrite,
            other if other.ends_with(".read") => Scope::TaskRead,
            other if other.ends_with(".consult") => Scope::AgentConsult,
            other if other.ends_with(".admin") => Scope::PolicyWrite,
            other => bail!("unknown skill `{other}`"),
        })
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Named bundles of scopes. **Not** a privilege ladder — Admin ⊄ Act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopePreset {
    Read,
    Consult,
    Act,
    Admin,
}

impl ScopePreset {
    pub fn scopes(self) -> &'static [Scope] {
        match self {
            ScopePreset::Read => &[
                Scope::AgentRead,
                Scope::TaskRead,
                Scope::MessageRead,
                Scope::AgentDiscover,
                Scope::Subscribe,
            ],
            ScopePreset::Consult => &[Scope::AgentConsult, Scope::TaskPropose],
            ScopePreset::Act => &[
                Scope::TaskCreate,
                Scope::TaskExecute,
                Scope::MessageSend,
                Scope::ToolInvoke,
                Scope::Delegate,
            ],
            ScopePreset::Admin => &[
                Scope::AgentRegister,
                Scope::AgentDelete,
                Scope::PolicyWrite,
                Scope::AuditRead,
                Scope::TaskApprove,
                Scope::SecretsRead,
            ],
        }
    }
}

/// Preset roles = bundles of scopes. Admin does **not** get Act.
///
/// | Role | Presets |
/// |------|---------|
/// | `Reader` | Read |
/// | `Contributor` | Read + Consult |
/// | `Operator` | Read + Consult + Act |
/// | `Admin` | Admin only |
/// | `Service` | Read + Consult + Act + Admin (hub machine) |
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
    pub fn presets(self) -> &'static [ScopePreset] {
        match self {
            Role::Reader => &[ScopePreset::Read],
            Role::Contributor => &[ScopePreset::Read, ScopePreset::Consult],
            Role::Operator => &[ScopePreset::Read, ScopePreset::Consult, ScopePreset::Act],
            Role::Admin => &[ScopePreset::Admin],
            Role::Service => &[
                ScopePreset::Read,
                ScopePreset::Consult,
                ScopePreset::Act,
                ScopePreset::Admin,
            ],
        }
    }

    pub fn scopes(self) -> impl Iterator<Item = Scope> {
        self.presets()
            .iter()
            .flat_map(|p| p.scopes().iter().copied())
    }

    pub fn grants(self, scope: Scope) -> bool {
        self.scopes().any(|s| s == scope)
    }
}

/// Intersection of two scope sets (delegation attenuation).
pub fn intersect_scopes(a: &[Scope], b: &[Scope]) -> Vec<Scope> {
    a.iter().copied().filter(|s| b.contains(s)).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Principal {
    pub agent_id: String,
    pub tenant_id: String,
    pub roles: Vec<Role>,
}

impl Principal {
    pub fn scopes(&self) -> Vec<Scope> {
        let mut out = Vec::new();
        for role in &self.roles {
            for s in role.scopes() {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        out
    }

    pub fn can_invoke(&self, scope: Scope) -> bool {
        self.roles.iter().any(|r| r.grants(scope))
    }

    pub fn authorize(&self, skill: &str) -> Result<()> {
        let scope = Scope::required_for_skill(skill)?;
        if self.can_invoke(scope) {
            Ok(())
        } else {
            bail!(
                "principal {} (roles {:?}) lacks scope `{scope}` for skill `{skill}`",
                self.agent_id,
                self.roles
            )
        }
    }
}
