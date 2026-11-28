//! Fine-grained RBAC — independent scopes; four names are **presets**, not a ladder.
//!
//! Wired only to skills that exist today on the gateway adapters:
//! `supplier.read`, `investigate`, `negotiate` (and `peer.message` when peers are registered).
//!
//! - [`Scope`] — `resource:verb` capability
//! - [`ScopePreset`] — Read / Consult / Act / Admin bundles
//! - [`Role`] — preset role → union of scopes (**Admin does not include Act**)

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// Capabilities used by live Coop skills. Independent — Admin ≠ Act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scope {
    /// `supplier.read` — read data, returns an A2A [`crate::a2a::Task`].
    #[serde(rename = "task:read")]
    TaskRead,
    /// `investigate` — ask / enrich (advisory).
    #[serde(rename = "agent:consult")]
    AgentConsult,
    /// `negotiate` — run a workflow skill, returns an A2A [`crate::a2a::Task`].
    #[serde(rename = "task:execute")]
    TaskExecute,
    /// `peer.message` — hub agent↔agent messaging.
    #[serde(rename = "message:send")]
    MessageSend,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::TaskRead => "task:read",
            Scope::AgentConsult => "agent:consult",
            Scope::TaskExecute => "task:execute",
            Scope::MessageSend => "message:send",
        }
    }

    /// Required scope for a **known** skill. Unknown → deny.
    pub fn required_for_skill(skill: &str) -> Result<Self> {
        Ok(match skill.trim() {
            "supplier.read" => Scope::TaskRead,
            "investigate" => Scope::AgentConsult,
            "negotiate" => Scope::TaskExecute,
            "peer.message" => Scope::MessageSend,
            other => bail!("unknown skill `{other}`"),
        })
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Named bundles. **Not** a privilege ladder — Admin ⊄ Act.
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
            ScopePreset::Read => &[Scope::TaskRead],
            ScopePreset::Consult => &[Scope::AgentConsult],
            ScopePreset::Act => &[Scope::TaskExecute, Scope::MessageSend],
            // No admin-only skills on the gateway yet (register / policy / audit).
            ScopePreset::Admin => &[],
        }
    }
}

/// Roles → presets. Admin alone cannot call live communication skills.
///
/// | Role | Presets | Live skills |
/// |------|---------|-------------|
/// | Reader | Read | `supplier.read` |
/// | Contributor | Read + Consult | + `investigate` |
/// | Operator | Read + Consult + Act | + `negotiate`, `peer.message` |
/// | Admin | Admin | (none wired yet) |
/// | Service | all | everything |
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
