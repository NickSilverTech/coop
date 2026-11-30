//! Coop **domain** layer — pure model, no I/O.
//!
//! - [`rbac`] — Role / Scope / Principal
//! - [`trust`] — TrustScore from identity
//! - [`a2a`] — Task, Message
//! - [`fleet`] — Fleet of agents (conversation roles)

pub mod a2a;
pub mod fleet;
pub mod rbac;
pub mod trust;

pub use a2a::*;
pub use fleet::{Fleet, FleetAgent, FleetRole};
pub use rbac::*;
pub use trust::{IdentityProof, TrustScore};
