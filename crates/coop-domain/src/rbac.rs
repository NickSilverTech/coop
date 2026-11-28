//! Fine-grained RBAC for the **A2A hub** (`coop-a2a`), not Lindle product skills.
//!
//! Gateway path: `message/send` → skill string → any [`AgentBackend`](coop-a2a).
//! Skill ids stay free-form on adapters; AuthZ only classifies them into scopes.
//!
//! - [`Scope`] — `resource:verb` (independent; Admin ≠ Act)
//! - [`ScopePreset`] — Read / Consult / Act / Admin bundles
//! - [`Role`] — presets; Admin alone cannot invoke skills

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// Hub capabilities. Adapters (Lindle or otherwise) keep their own skill strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scope {
    /// Skill that reads data / returns a Task artifact (`*.read`).
    #[serde(rename = "task:read")]
    TaskRead,
    /// Advisory skill (`*.consult`).
    #[serde(rename = "agent:consult")]
    AgentConsult,
    /// Invoke a skill via hub `message/send` (default for unknown skill ids).
    #[serde(rename = "task:execute")]
    TaskExecute,
    /// Agent↔agent messaging (`peer.message`).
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

    /// Classify a free-form skill id for hub AuthZ (no Lindle name list).
    ///
    /// - `peer.message` → `message:send`
    /// - `*.read` → `task:read`
    /// - `*.consult` → `agent:consult`
    /// - anything else → `task:execute` (generic adapter skill)
    pub fn required_for_skill(skill: &str) -> Result<Self> {
        let s = skill.trim();
        if s.is_empty() {
            bail!("missing skill");
        }
        Ok(if s == "peer.message" {
            Scope::MessageSend
        } else if s.ends_with(".read") {
            Scope::TaskRead
        } else if s.ends_with(".consult") {
            Scope::AgentConsult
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
            // Hub registry / policy skills not wired yet.
            ScopePreset::Admin => &[],
        }
    }
}

/// Roles → presets. Communicating agents need Act (Operator), not Admin alone.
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
