//! Connect adapters + build Agent Card.

use crate::agent_backend::{AgentBackend, AgentRegistry};
use crate::card::{security_for_auth, AgentCard, Skill};
use crate::lindle::LindleOrleansClient;
use crate::mas::MasHttpClient;
use crate::mcp::LindleMcpClient;
use crate::peer::A2aPeerClient;
use anyhow::{bail, Result};
use coop_application::{AgentBackendConfig, AgentBackendKind, OrchestratorConfig};
use coop_domain::Scope;
use coop_identity::IdentityAuth;
use std::sync::Arc;

pub async fn connect_backends(orch: &OrchestratorConfig) -> Result<AgentRegistry> {
    let mut connected: Vec<Arc<dyn AgentBackend>> = Vec::new();
    let mut mas_base_ready: Vec<String> = Vec::new();

    for cfg in &orch.backends {
        let backend: Arc<dyn AgentBackend> = match cfg.kind {
            AgentBackendKind::AgentsHttp => Arc::new(LindleOrleansClient::new(cfg.clone())),
            AgentBackendKind::Mcp => Arc::new(LindleMcpClient::new(cfg.clone())),
            AgentBackendKind::A2aPeer => Arc::new(A2aPeerClient::new(cfg.clone())),
            AgentBackendKind::MasHttp => Arc::new(MasHttpClient::new(cfg.clone())),
        };

        // One health probe per MAS base URL (many adapters share the same FastAPI).
        let skip_health = cfg.kind == AgentBackendKind::MasHttp
            && mas_base_ready.iter().any(|u| u == &cfg.base_url);

        if skip_health {
            tracing::info!(id = %cfg.id, url = %cfg.base_url, "MAS adapter registered (shared health)");
            connected.push(backend);
            continue;
        }

        match backend.ensure_ready().await {
            Ok(()) => {
                if cfg.kind == AgentBackendKind::MasHttp {
                    mas_base_ready.push(cfg.base_url.clone());
                }
                connected.push(backend);
            }
            Err(e) if cfg.required => {
                bail!("required agent `{}` failed: {e}", cfg.id);
            }
            Err(e) => tracing::warn!(id = %cfg.id, error = %e, "optional agent down"),
        }
    }

    if connected.is_empty() {
        bail!("no agents connected — set AGENTS_SERVICE_URL, COOP_MCP_URL / LINDLE_MCP_URL, COOP_PEERS_JSON, and/or MAS_BASE_URL");
    }
    Ok(AgentRegistry::new(connected))
}

pub fn build_card(public_url: &str, orch: &OrchestratorConfig, auth: &IdentityAuth) -> AgentCard {
    let mut skills = Vec::new();
    for cfg in &orch.backends {
        push_skills(&mut skills, cfg);
    }
    AgentCard {
        name: "coop-gateway".into(),
        description: "Auth hub — route A2A to registered agent adapters.".into(),
        url: public_url.into(),
        version: "0.1.0".into(),
        skills,
        security: security_for_auth(auth.jwt_enabled(), auth.mtls_enabled()),
    }
}

fn push_skills(skills: &mut Vec<Skill>, cfg: &AgentBackendConfig) {
    for skill_id in &cfg.skills {
        if skills.iter().any(|s| s.id == *skill_id) {
            continue;
        }
        skills.push(Skill {
            id: skill_id.clone(),
            name: skill_id.clone(),
            description: format!("via agent `{}`", cfg.id),
            scopes: Scope::for_skill(skill_id).into_iter().collect(),
        });
    }
}
