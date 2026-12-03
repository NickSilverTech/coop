//! MAS FastAPI skill→route factory (`MAS_BASE_URL` + `MAS_SECRET`).

use crate::backend::{AgentBackendConfig, AgentBackendKind, AuthStyle, SkillRoute};
use crate::backends::routes::{get, post, post_query};
use crate::backends::url_secret;
use anyhow::Result;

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

/// One `mas` adapter with the fixed procurement route map.
pub fn mas_from_env() -> Result<Vec<AgentBackendConfig>> {
    let Some((base_url, auth_secret)) = url_secret("MAS_BASE_URL", "MAS_SECRET")? else {
        return Ok(Vec::new());
    };

    let routes = default_routes();
    let skills: Vec<String> = routes.iter().map(|r| r.skill.clone()).collect();

    Ok(vec![AgentBackendConfig {
        id: "mas".into(),
        kind: AgentBackendKind::MasHttp,
        base_url,
        auth_secret,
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
