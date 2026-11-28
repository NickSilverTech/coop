//! Generic RBAC — clear roles + levels; scopes are permission classes.
//!
//! Defined here in the **domain** layer (`coop-domain::rbac`):
//! - [`Role`] — who you are (generic, product-agnostic)
//! - [`RbacLevel`] — how strong the grant is
//! - [`Scope`] — permission class (not a product skill name)
//!
//! Skills are free-form strings on adapters. AuthZ maps a skill → [`Scope`]
//! via [`Scope::from_skill`], then checks
//! [`Role::max_level`] ≥ [`Scope::required_level`].

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// Permission class — independent of any product skill id.
///
/// Skill strings stay free-form on adapters; classify with [`Scope::from_skill`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Read,
    Consult,
    Act,
    Admin,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Read => "read",
            Scope::Consult => "consult",
            Scope::Act => "act",
            Scope::Admin => "admin",
        }
    }

    pub fn required_level(self) -> RbacLevel {
        match self {
            Scope::Read => RbacLevel::Read,
            Scope::Consult => RbacLevel::Consult,
            Scope::Act => RbacLevel::Act,
            Scope::Admin => RbacLevel::Admin,
        }
    }

    /// Classify a free-form skill id into a permission class.
    ///
    /// Convention: `*.read` → Read, `*.consult` → Consult, `*.admin` → Admin,
    /// everything else (`negotiate`, `investigate`, …) → Act.
    pub fn from_skill(skill: &str) -> Self {
        let s = skill.trim();
        if s.ends_with(".admin") || s == "admin" {
            Scope::Admin
        } else if s.ends_with(".consult") || s == "consult" {
            Scope::Consult
        } else if s.ends_with(".read") || s == "read" {
            Scope::Read
        } else {
            Scope::Act
        }
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Clearance ladder (generic): Read < Consult < Act < Admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RbacLevel {
    Read = 1,
    Consult = 2,
    Act = 3,
    Admin = 4,
}

/// Generic RBAC roles — not tied to negotiation/supplier product names.
///
/// | Role | max_level | Typical use |
/// |------|-----------|-------------|
/// | `Reader` | Read | read-only callers |
/// | `Contributor` | Consult | enrich / advise |
/// | `Operator` | Act | run skills that change workflow state |
/// | `Admin` | Admin | full authority |
/// | `Service` | Admin | gateway / machine identity |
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
    /// Ceiling level this role confers on **any** scope.
    pub fn max_level(self) -> RbacLevel {
        match self {
            Role::Reader => RbacLevel::Read,
            Role::Contributor => RbacLevel::Consult,
            Role::Operator => RbacLevel::Act,
            Role::Admin | Role::Service => RbacLevel::Admin,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Principal {
    pub agent_id: String,
    pub tenant_id: String,
    pub roles: Vec<Role>,
}

impl Principal {
    pub fn level_for(&self, _scope: Scope) -> Option<RbacLevel> {
        self.roles.iter().map(|r| r.max_level()).max()
    }

    pub fn can_invoke(&self, scope: Scope) -> bool {
        self.level_for(scope)
            .is_some_and(|lvl| lvl >= scope.required_level())
    }

    pub fn authorize(&self, skill: &str) -> Result<()> {
        let scope = Scope::from_skill(skill);
        if self.can_invoke(scope) {
            Ok(())
        } else {
            bail!(
                "principal {} (roles {:?}) lacks {scope} at RBAC >= {:?} for skill `{skill}`",
                self.agent_id,
                self.roles,
                scope.required_level()
            )
        }
    }
}
