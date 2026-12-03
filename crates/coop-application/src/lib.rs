//! Application layer — hub agent registry + fleets.

pub mod backend;
mod backends;
mod orchestrator;

pub use backend::{AgentBackendConfig, AgentBackendKind, AuthStyle, SkillRoute};
pub use backends::{demo_procurement_fleet, fleets_from_env};
pub use orchestrator::OrchestratorConfig;
