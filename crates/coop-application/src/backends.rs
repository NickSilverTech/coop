//! Env factories — each returns [`AgentBackendConfig`] for the hub registry.

use crate::backend::{AgentBackendConfig, AgentBackendKind, AuthStyle};
use anyhow::{bail, Context, Result};
use serde::Deserialize;

fn url_secret(url_var: &str, secret_var: &str) -> Result<Option<(String, String)>> {
    let Ok(url) = std::env::var(url_var) else {
        return Ok(None);
    };
    let url = url.trim().trim_end_matches('/').to_string();
    if url.is_empty() {
        return Ok(None);
    }
    let secret = std::env::var(secret_var)
        .with_context(|| format!("{url_var} set but {secret_var} missing"))?;
    if secret.trim().is_empty() {
        bail!("{secret_var} must not be empty");
    }
    Ok(Some((url, secret)))
}

fn skills_csv(var: &str, default: &[&str]) -> Vec<String> {
    std::env::var(var)
        .ok()
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.iter().map(|s| (*s).to_string()).collect())
}

pub fn lindle_orleans_from_env() -> Result<Option<AgentBackendConfig>> {
    let Some((base_url, auth_secret)) = url_secret("AGENTS_SERVICE_URL", "AGENTS_INTERNAL_SECRET")?
    else {
        return Ok(None);
    };
    Ok(Some(AgentBackendConfig {
        id: "agents-http".into(),
        kind: AgentBackendKind::AgentsHttp,
        base_url,
        auth_secret,
        auth_style: AuthStyle::BearerAndLindleHeader,
        health_path: "/health".into(),
        default_tenant_id: "demo-tenant".into(),
        skills: skills_csv("COOP_AGENTS_SKILLS", &["task.execute", "task.read"]),
        priority: 10,
        required: true,
        http_method: String::new(),
        http_path: String::new(),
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
        http_method: String::new(),
        http_path: String::new(),
    }))
}

#[derive(Deserialize)]
struct PeerJson {
    id: String,
    url: String,
    #[serde(default)]
    secret: String,
    #[serde(default)]
    skills: Option<Vec<String>>,
    #[serde(default)]
    priority: Option<u32>,
    #[serde(default)]
    required: Option<bool>,
}

/// `COOP_PEERS_JSON` = `[{"id":"agent-a","url":"http://…","secret":"…"}]`
pub fn peers_from_env() -> Result<Vec<AgentBackendConfig>> {
    let Ok(raw) = std::env::var("COOP_PEERS_JSON") else {
        return Ok(Vec::new());
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    let peers: Vec<PeerJson> = serde_json::from_str(raw).context("parse COOP_PEERS_JSON")?;
    peers
        .into_iter()
        .map(|p| {
            let id = p.id.trim().to_string();
            if id.is_empty() {
                bail!("COOP_PEERS_JSON entry missing id");
            }
            let base_url = p.url.trim().trim_end_matches('/').to_string();
            if base_url.is_empty() {
                bail!("peer `{id}` missing url");
            }
            Ok(AgentBackendConfig {
                id,
                kind: AgentBackendKind::A2aPeer,
                base_url,
                auth_secret: p.secret,
                auth_style: AuthStyle::Bearer,
                health_path: "/.well-known/agent.json".into(),
                default_tenant_id: "shared".into(),
                skills: p.skills.unwrap_or_else(|| vec!["peer.message".into()]),
                priority: p.priority.unwrap_or(50),
                required: p.required.unwrap_or(false),
                http_method: String::new(),
                http_path: String::new(),
            })
        })
        .collect()
}

#[derive(Deserialize)]
struct MasAgentJson {
    id: String,
    #[serde(default)]
    skills: Option<Vec<String>>,
    method: String,
    path: String,
    #[serde(default)]
    priority: Option<u32>,
    #[serde(default)]
    required: Option<bool>,
}

fn mas(id: &str, skill: &str, method: &str, path: &str, priority: u32) -> MasAgentJson {
    MasAgentJson {
        id: id.into(),
        skills: Some(vec![skill.into()]),
        method: method.into(),
        path: path.into(),
        priority: Some(priority),
        required: Some(false),
    }
}

/// All public MultiAgentSystem FastAPI routes (from live OpenAPI).
fn default_mas_agents() -> Vec<MasAgentJson> {
    vec![
        // Catalog / analysis
        mas(
            "mas-agents",
            "agents.read",
            "GET",
            "/analysis/getAgents",
            20,
        ),
        mas(
            "mas-authentic-scope",
            "authentic_scope.read",
            "GET",
            "/analysis/getAuthenticScopeAgents",
            21,
        ),
        mas(
            "mas-agent-actions",
            "agent_actions.read",
            "GET",
            "/analysis/agentActions",
            22,
        ),
        mas(
            "mas-finance",
            "finance.read",
            "GET",
            "/analysis/financeAgent",
            23,
        ),
        mas(
            "mas-data",
            "data.read",
            "GET",
            "/analysis/dataScientistAgent",
            24,
        ),
        mas(
            "mas-clutch",
            "clutch.consult",
            "POST",
            "/analysis/clutchAgent",
            25,
        ),
        mas(
            "mas-clutch-search",
            "clutch.read",
            "POST",
            "/analysis/clutchSearch",
            26,
        ),
        mas(
            "mas-community",
            "community.consult",
            "POST",
            "/analysis/community",
            27,
        ),
        mas(
            "mas-reddit",
            "reddit.consult",
            "POST",
            "/analysis/redditAgent",
            28,
        ),
        mas(
            "mas-linkedin-test",
            "linkedin.read",
            "GET",
            "/analysis/linkedinTest",
            29,
        ),
        mas(
            "mas-linkedin",
            "linkedin.consult",
            "POST",
            "/analysis/linkedinAgent",
            30,
        ),
        mas(
            "mas-linkedin-search",
            "linkedin.search",
            "POST",
            "/analysis/linkedinSearch",
            31,
        ),
        mas(
            "mas-linkedin-scraper",
            "linkedin.scrape",
            "POST",
            "/analysis/linkedinScraper",
            32,
        ),
        // Decision
        mas(
            "mas-negotiate",
            "negotiate.execute",
            "POST",
            "/decision/negotiate-agent/",
            40,
        ),
        mas(
            "mas-negotiate-demo",
            "negotiate.read",
            "GET",
            "/decision/negotiateAgent",
            41,
        ),
        mas(
            "mas-group-chat",
            "group_chat.execute",
            "POST",
            "/decision/groupChat",
            42,
        ),
        mas("mas-vote", "vote.execute", "POST", "/decision/vote", 43),
        mas(
            "mas-advanced-chat",
            "chat.execute",
            "POST",
            "/decision/advancedChat",
            44,
        ),
        // GenAI
        mas("mas-ares", "ares.consult", "GET", "/gen/aresAgent", 50),
        mas(
            "mas-raport",
            "raport.consult",
            "GET",
            "/gen/raportAgent",
            51,
        ),
        mas(
            "mas-youtube",
            "youtube.consult",
            "GET",
            "/gen/youtubeAgent",
            52,
        ),
        mas(
            "mas-youtube-urls",
            "youtube_urls.consult",
            "POST",
            "/gen/youtubeAgentUrls",
            53,
        ),
        mas(
            "mas-youtube-artist",
            "youtube_artist.read",
            "GET",
            "/gen/youtubeArtist",
            54,
        ),
    ]
}

/// `MAS_BASE_URL` + optional `MAS_AGENTS_JSON` (defaults: full MAS OpenAPI surface).
pub fn mas_from_env() -> Result<Vec<AgentBackendConfig>> {
    let Ok(base_url) = std::env::var("MAS_BASE_URL") else {
        return Ok(Vec::new());
    };
    let base_url = base_url.trim().trim_end_matches('/').to_string();
    if base_url.is_empty() {
        return Ok(Vec::new());
    }
    let auth_secret = std::env::var("MAS_SECRET").unwrap_or_else(|_| "mas-local".into());
    let agents = match std::env::var("MAS_AGENTS_JSON") {
        Ok(raw) if !raw.trim().is_empty() => {
            serde_json::from_str(raw.trim()).context("parse MAS_AGENTS_JSON")?
        }
        _ => default_mas_agents(),
    };
    agents
        .into_iter()
        .map(|a| {
            let id = a.id.trim().to_string();
            if id.is_empty() {
                bail!("MAS agent missing id");
            }
            let method = a.method.trim().to_uppercase();
            if method != "GET" && method != "POST" {
                bail!("MAS agent `{id}` method must be GET or POST");
            }
            let path = a.path.trim().to_string();
            if path.is_empty() {
                bail!("MAS agent `{id}` missing path");
            }
            Ok(AgentBackendConfig {
                id,
                kind: AgentBackendKind::MasHttp,
                base_url: base_url.clone(),
                auth_secret: auth_secret.clone(),
                auth_style: AuthStyle::Bearer,
                health_path: "/docs".into(),
                default_tenant_id: "demo-tenant".into(),
                skills: a
                    .skills
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| vec!["task.execute".into()]),
                priority: a.priority.unwrap_or(20),
                required: a.required.unwrap_or(false),
                http_method: method,
                http_path: path,
            })
        })
        .collect()
}
