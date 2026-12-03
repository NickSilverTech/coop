//! Lindle AgentsHttp + MCP factories.

use crate::backend::{AgentBackendConfig, AgentBackendKind, AuthStyle, SkillRoute};
use crate::backends::routes::{filter_skills, get, post, routes_from_json};
use crate::backends::{env_nonempty, skills_csv, url_secret};
use anyhow::Result;

/// Live Lindle Agents surface → Coop skills.
/// Path `{params}` filled from message data (`tenantId` falls back to `default_tenant_id`).
fn default_agent_routes() -> Vec<SkillRoute> {
    let mut r = Vec::new();
    r.extend(post("/agents/investigate", &["investigate.execute"]));
    r.extend(get(
        "/agents/investigate/{tenantId}/{insightId}/{correlationId}",
        &["investigate.read"],
    ));
    r.extend(post("/agents/correlate", &["correlate.execute"]));
    r.extend(post("/agents/negotiate", &["lindle.negotiate"]));
    r.extend(post("/agents/optimize-portfolio", &["portfolio.optimize"]));
    r.extend(post("/agents/feedback", &["feedback.execute"]));
    r.extend(get(
        "/agents/tenant-profile/{tenantId}",
        &["tenant_profile.read"],
    ));
    r.extend(post("/agents/contract/request", &["contract.request"]));
    r.extend(post("/agents/contract/draft", &["contract.draft"]));
    r.extend(post("/agents/contract/dpa", &["contract.dpa"]));
    r.extend(get(
        "/agents/contract/{tenantId}/{contractId}",
        &["contract.read"],
    ));
    r.extend(get("/agents/runs", &["runs.read"]));
    // Legacy demo skills
    r.extend(post("/agents/task.execute", &["task.execute"]));
    r.extend(post("/agents/task.read", &["task.read"]));
    r
}

pub fn lindle_orleans_from_env() -> Result<Option<AgentBackendConfig>> {
    let Some((base_url, auth_secret)) = url_secret("AGENTS_SERVICE_URL", "AGENTS_INTERNAL_SECRET")?
    else {
        return Ok(None);
    };

    let routes = if let Some(raw) = env_nonempty("AGENTS_ROUTES_JSON") {
        routes_from_json(&raw, "AGENTS_ROUTES_JSON")?
    } else {
        let defaults = default_agent_routes();
        match env_nonempty("COOP_AGENTS_SKILLS") {
            Some(csv) => filter_skills(defaults, &csv),
            None => defaults,
        }
    };
    let skills: Vec<String> = routes.iter().map(|r| r.skill.clone()).collect();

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
        routes,
    }))
}

pub fn lindle_mcp_from_env() -> Result<Option<AgentBackendConfig>> {
    let pair = match url_secret("COOP_MCP_URL", "MCP_SERVER_SECRET")? {
        Some(p) => Some(p),
        None => url_secret("LINDLE_MCP_URL", "MCP_SERVER_SECRET")?,
    };
    let Some((base_url, auth_secret)) = pair else {
        return Ok(None);
    };
    Ok(Some(AgentBackendConfig {
        id: "mcp".into(),
        kind: AgentBackendKind::Mcp,
        base_url,
        auth_secret,
        auth_style: AuthStyle::McpSecret,
        health_path: "/mcp".into(),
        default_tenant_id: "demo-tenant".into(),
        skills: skills_csv("COOP_MCP_SKILLS", &["task.read"]),
        priority: 0,
        required: false,
        routes: vec![],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_covers_live_lindle_agents() {
        let r = default_agent_routes();
        for skill in [
            "investigate.execute",
            "correlate.execute",
            "lindle.negotiate",
            "portfolio.optimize",
            "feedback.execute",
            "tenant_profile.read",
            "contract.request",
            "contract.draft",
            "contract.dpa",
            "contract.read",
            "runs.read",
        ] {
            assert!(r.iter().any(|x| x.skill == skill), "missing skill {skill}");
        }
    }
}
