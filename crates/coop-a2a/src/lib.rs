//! Auth hub over registered [`AgentBackend`] adapters.

// Axum helpers return `Result<T, Response>`; Response is intentionally large.
#![allow(clippy::result_large_err)]

pub mod adapters;
pub mod agent_backend;
pub mod card;
pub mod connect;
pub mod http;
pub mod hub;
pub mod models;
pub mod observability;

pub use adapters::client::A2aClient;
pub use adapters::{lindle, mas, mcp, peer};

pub use agent_backend::{AgentBackend, AgentRegistry};
pub use card::{AgentCapabilities, AgentCard, AgentExtension, McpBinding};
pub use hub::{AuthContext, HubError, HubService};
pub use models::*;

pub(crate) fn unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
