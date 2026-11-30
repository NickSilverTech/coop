//! Application layer — hub agent registry.

pub mod backend;
mod backends;
mod orchestrator;

pub use backend::{AgentBackendConfig, AgentBackendKind, AuthStyle, SkillRoute};
pub use orchestrator::OrchestratorConfig;
