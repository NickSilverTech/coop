//! Hub AuthZ: fine-grained scopes, four presets on roles (not a ladder).
//!
//! Admin does **not** imply Act. Skill ids stay free-form on adapters;
//! the hub classifies them into a [`Scope`].

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// `resource:verb` capabilities (independent — none implies another).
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
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::AgentRead => "agent:read",
            Scope::TaskRead => "task:read",
            Scope::MessageRead => "message:read",
            Scope::AgentConsult => "agent:consult",
            Scope::TaskCreate => "task:create",
            Scope::TaskExecute => "task:execute",
            Scope::ToolInvoke => "tool:invoke",
            Scope::AgentRegister => "agent:register",
            Scope::AgentDelete => "agent:delete",
            Scope::PolicyWrite => "policy:write",
            Scope::AuditRead => "audit:read",
        }
    }

    /// Free-form skill → scope (hub convention, not a Lindle whitelist).
    pub fn required_for_skill(skill: &str) -> Result<Self> {
        let s = skill.trim();
        if s.is_empty() {
            bail!("missing skill");
        }
        Ok(if s.ends_with(".read") {
            Scope::TaskRead
        } else if s.ends_with(".consult") {
            Scope::AgentConsult
        } else if s == "peer.message" {
            Scope::ToolInvoke
        } else {
            Scope::TaskExecute
        })
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Preset roles = bundles of scopes. Admin ≠ Act.
///
/// Read = agent:read, task:read, message:read  
/// Consult = agent:consult  
/// Act = task:create, task:execute, tool:invoke  
/// Admin = agent:register, agent:delete, policy:write, audit:read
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
    pub fn scopes(self) -> &'static [Scope] {
        match self {
            Role::Reader => &[Scope::AgentRead, Scope::TaskRead, Scope::MessageRead],
            Role::Contributor => &[
                Scope::AgentRead,
                Scope::TaskRead,
                Scope::MessageRead,
                Scope::AgentConsult,
            ],
            Role::Operator => &[
                Scope::AgentRead,
                Scope::TaskRead,
                Scope::MessageRead,
                Scope::AgentConsult,
                Scope::TaskCreate,
                Scope::TaskExecute,
                Scope::ToolInvoke,
            ],
            Role::Admin => &[
                Scope::AgentRegister,
                Scope::AgentDelete,
                Scope::PolicyWrite,
                Scope::AuditRead,
            ],
            Role::Service => &[
                Scope::AgentRead,
                Scope::TaskRead,
                Scope::MessageRead,
                Scope::AgentConsult,
                Scope::TaskCreate,
                Scope::TaskExecute,
                Scope::ToolInvoke,
                Scope::AgentRegister,
                Scope::AgentDelete,
                Scope::PolicyWrite,
                Scope::AuditRead,
            ],
        }
    }

    pub fn grants(self, scope: Scope) -> bool {
        self.scopes().contains(&scope)
    }
}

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
    pub fn can_invoke(&self, scope: Scope) -> bool {
        self.roles.iter().any(|r| r.grants(scope))
    }

    pub fn authorize(&self, skill: &str) -> Result<()> {
        let scope = Scope::required_for_skill(skill)?;
        if self.can_invoke(scope) {
            Ok(())
        } else {
            bail!(
                "principal {} (roles {:?}) lacks `{scope}` for skill `{skill}`",
                self.agent_id,
                self.roles
            )
        }
    }
}
