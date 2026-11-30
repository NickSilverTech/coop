//! Generic HTTP skill→route adapter factory (`MAS_BASE_URL`).

use crate::backend::{AgentBackendConfig, AgentBackendKind, AuthStyle};
use crate::backends::routes::{routes_from_default, routes_from_json};
use crate::backends::{env_nonempty, env_or};
use anyhow::Result;

/// Procurement defaults only. Full MAS surface → `MAS_ROUTES_JSON`.
const DEFAULT_ROUTES: &[(&str, &str, bool, &[&str])] = &[
    ("GET", "/analysis/getAgents", false, &["agents.read"]),
    ("GET", "/analysis/financeAgent", false, &["finance.read"]),
    ("GET", "/analysis/dataScientistAgent", false, &["data.read"]),
    (
        "POST",
        "/decision/negotiate-agent/",
        false,
        &["negotiate.execute"],
    ),
    (
        "GET",
        "/decision/negotiateAgent",
        false,
        &["negotiate.read"],
    ),
    ("POST", "/decision/groupChat", true, &["group_chat.execute"]),
    ("POST", "/decision/vote", true, &["vote", "vote.execute"]),
];

/// One `mas` adapter: skill → HTTP route. Override with `MAS_ROUTES_JSON`.
pub fn mas_from_env() -> Result<Vec<AgentBackendConfig>> {
    let Some(base_url) = env_nonempty("MAS_BASE_URL") else {
        return Ok(Vec::new());
    };
    let base_url = base_url.trim_end_matches('/').to_string();

    let routes = match env_nonempty("MAS_ROUTES_JSON") {
        Some(raw) => routes_from_json(&raw, "MAS_ROUTES_JSON")?,
        None => routes_from_default(DEFAULT_ROUTES),
    };
    let skills: Vec<String> = routes.iter().map(|r| r.skill.clone()).collect();

    Ok(vec![AgentBackendConfig {
        id: env_or("MAS_AGENT_ID", "mas"),
        kind: AgentBackendKind::MasHttp,
        base_url,
        auth_secret: env_or("MAS_SECRET", "mas-local"),
        auth_style: AuthStyle::Bearer,
        health_path: "/docs".into(),
        default_tenant_id: "demo-tenant".into(),
        skills,
        priority: 20,
        required: false,
        routes,
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_vote_and_finance() {
        let r = routes_from_default(DEFAULT_ROUTES);
        assert!(r.iter().any(|x| x.skill == "vote" && x.query_only));
        assert!(r.iter().any(|x| x.skill == "finance.read"));
    }
}
