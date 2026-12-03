//! Env factories — each returns [`crate::backend::AgentBackendConfig`] for the hub registry.

mod fleets;
mod lindle;
mod mas;
mod peers;
mod routes;

pub use fleets::{demo_procurement_fleet, fleets_from_env};
pub use lindle::{lindle_mcp_from_env, lindle_orleans_from_env};
pub use mas::mas_from_env;
pub use peers::peers_from_env;

use anyhow::{bail, Context, Result};

pub(crate) fn url_secret(url_var: &str, secret_var: &str) -> Result<Option<(String, String)>> {
    let Some(url) = env_nonempty(url_var) else {
        return Ok(None);
    };
    let url = url.trim_end_matches('/').to_string();
    let secret = std::env::var(secret_var)
        .with_context(|| format!("{url_var} set but {secret_var} missing"))?;
    if secret.trim().is_empty() {
        bail!("{secret_var} must not be empty");
    }
    Ok(Some((url, secret.trim().to_string())))
}

pub(crate) fn env_nonempty(var: &str) -> Option<String> {
    std::env::var(var)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
