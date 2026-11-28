//! MCP backend factory (optional tool host URL).

use crate::backend::{AgentBackendConfig, AgentBackendKind, AuthStyle};
use anyhow::{bail, Result};

pub struct LindleMcpBackend;

impl LindleMcpBackend {
    pub fn from_env() -> Result<Option<AgentBackendConfig>> {
        let Ok(base_url) =
            std::env::var("LINDLE_MCP_URL").or_else(|_| std::env::var("COOP_MCP_URL"))
        else {
            return Ok(None);
        };
        let base_url = base_url.trim().trim_end_matches('/').to_string();
        if base_url.is_empty() {
            return Ok(None);
        }

        let auth_secret = std::env::var("MCP_SERVER_SECRET")
            .map_err(|_| anyhow::anyhow!("MCP URL is set but MCP_SERVER_SECRET is missing"))?;
        if auth_secret.trim().is_empty() {
            bail!("MCP_SERVER_SECRET must not be empty");
        }

        let skills = std::env::var("COOP_MCP_SKILLS")
            .ok()
            .map(|s| {
                s.split(',')
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec!["task.read".into()]);

        Ok(Some(AgentBackendConfig {
            id: "mcp".into(),
            kind: AgentBackendKind::Mcp,
            base_url,
            auth_secret,
            auth_style: AuthStyle::McpSecret,
            health_path: "/mcp".into(),
            default_tenant_id: "demo-tenant".into(),
            skills,
            priority: 0,
            required: false,
        }))
    }
}
