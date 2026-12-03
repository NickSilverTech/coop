//! MAS FastAPI skill→route factory (`MAS_BASE_URL`).

use crate::backend::{AgentBackendConfig, AgentBackendKind, AuthStyle, SkillRoute};
use crate::backends::routes::{get, post, post_query, routes_from_json};
use crate::backends::{env_nonempty, env_or};
use anyhow::Result;

/// Procurement defaults. Full surface → `MAS_ROUTES_JSON`.
fn default_routes() -> Vec<SkillRoute> {
    let mut r = Vec::new();
    r.extend(get("/analysis/getAgents", &["agents.read"]));
    r.extend(get("/analysis/financeAgent", &["finance.read"]));
    r.extend(get("/analysis/dataScientistAgent", &["data.read"]));
    r.extend(post("/decision/negotiate-agent/", &["negotiate.execute"]));
    r.extend(get("/decision/negotiateAgent", &["negotiate.read"]));
    r.extend(post_query("/decision/groupChat", &["group_chat.execute"]));
    r.extend(post_query("/decision/vote", &["vote", "vote.execute"]));
    r
}

/// One `mas` adapter: skill → HTTP route. Override with `MAS_ROUTES_JSON`.
pub fn mas_from_env() -> Result<Vec<AgentBackendConfig>> {
    let Some(base_url) = env_nonempty("MAS_BASE_URL") else {
        return Ok(Vec::new());
    };
    let base_url = base_url.trim_end_matches('/').to_string();

    let routes = match env_nonempty("MAS_ROUTES_JSON") {
        Some(raw) => routes_from_json(&raw, "MAS_ROUTES_JSON")?,
        None => default_routes(),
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
        let r = default_routes();
        assert!(r.iter().any(|x| x.skill == "vote" && x.query_only));
        assert!(r.iter().any(|x| x.skill == "finance.read"));
    }
}
