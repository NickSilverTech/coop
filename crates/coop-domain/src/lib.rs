//! Coop **domain** layer — pure model, no I/O.
//!
//! - [`auth`] — RBAC (`Role` / `Scope` / `Principal`), assurance levels, and authorization decisions
//! - [`a2a`] — Task, Message, Part, Artifact
//! - [`fleet`] — Fleet of agents (systems-only roster)

pub mod a2a;
pub mod auth;
pub mod fleet;

pub use a2a::*;
pub use auth::{
    assurance_relax_enabled, AssuranceLevel, AuthenticationEvidence, AuthorizationDecision,
    AuthorizationRequest, AuthorizationVersion, DenialReason, IdentityProof, Principal,
    PrincipalStatus, Role, Scope, TrustScore,
};
pub use fleet::{validate_fleet_id, Fleet, FleetAgent, FleetRole, FleetStatus, MemberStatus};
