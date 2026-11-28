//! AgentsHttp backend factory (optional Lindle Orleans URL).

use crate::backend::{AgentBackendConfig, AgentBackendKind, AuthStyle};
use anyhow::{bail, Result};

pub struct LindleOrleansBackend;

impl LindleOrleansBackend {
    pub fn from_env() -> Result<Option<AgentBackendConfig>> {
        let Ok(base_url) = std::env::var("AGENTS_SERVICE_URL") else {
            return Ok(None);
        };
        let base_url = base_url.trim().trim_end_matches('/').to_string();
        if base_url.is_empty() {
            return Ok(None);
        }

        let auth_secret = std::env::var("AGENTS_INTERNAL_SECRET").map_err(|_| {
            anyhow::anyhow!("AGENTS_SERVICE_URL is set but AGENTS_INTERNAL_SECRET is missing")
        })?;
        if auth_secret.trim().is_empty() {
            bail!("AGENTS_INTERNAL_SECRET must not be empty");
        }

        let skills = skills_from_env("COOP_AGENTS_SKILLS", &["task.execute", "task.read"]);

        Ok(Some(AgentBackendConfig {
            id: "agents-http".into(),
            kind: AgentBackendKind::AgentsHttp,
            base_url,
            auth_secret,
            auth_style: AuthStyle::BearerAndLindleHeader,
            health_path: "/health".into(),
            default_tenant_id: "demo-tenant".into(),
            skills,
            priority: 10,
            required: true,
        }))
    }
}

pub type LindleBackend = LindleOrleansBackend;

fn skills_from_env(var: &str, default: &[&str]) -> Vec<String> {
    std::env::var(var)
        .ok()
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| default.iter().map(|s| (*s).to_string()).collect())
}
