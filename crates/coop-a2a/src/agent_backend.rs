//! Runtime agent adapter trait + registry.

use crate::models::{JsonRpcRequest, JsonRpcResponse};
use anyhow::Result;
use coop_recipes::ToolSchema;
use coop_registry::AgentBackendConfig;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock};

type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait AgentBackend: Send + Sync {
    fn config(&self) -> &AgentBackendConfig;
    fn id(&self) -> &str {
        &self.config().id
    }
    fn ensure_ready(&self) -> BoxFut<'_, Result<()>>;
    fn dispatch_skill<'a>(
        &'a self,
        skill: &'a str,
        req: &'a JsonRpcRequest,
    ) -> BoxFut<'a, Result<JsonRpcResponse>>;
    /// MCP `tools/list` schema for this skill, when the backend can discover it.
    fn tool_schema<'a>(&'a self, _skill: &'a str) -> BoxFut<'a, Option<ToolSchema>> {
        Box::pin(async { None })
    }
    /// MCP tool names from `tools/list`. Non-MCP backends return `None`.
    fn list_mcp_tools(&self) -> BoxFut<'_, Result<Option<Vec<String>>>> {
        Box::pin(async { Ok(None) })
    }
}

/// Shared mutable registry — env seed + `POST /agents/connect`.
#[derive(Clone, Default)]
pub struct AgentRegistry {
    agents: Arc<RwLock<Vec<Arc<dyn AgentBackend>>>>,
}

impl AgentRegistry {
    pub fn new(agents: Vec<Arc<dyn AgentBackend>>) -> Self {
        let mut agents = agents;
        agents.sort_by_key(|b| b.config().priority);
        Self {
            agents: Arc::new(RwLock::new(agents)),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.agents.read().map(|g| g.is_empty()).unwrap_or(true)
    }

    pub fn upsert(&self, backend: Arc<dyn AgentBackend>) {
        let mut g = self.agents.write().expect("agent registry");
        match g.iter().position(|b| b.id() == backend.id()) {
            Some(i) => g[i] = backend,
            None => g.push(backend),
        }
        g.sort_by_key(|b| b.config().priority);
    }

    pub fn ids(&self) -> Vec<String> {
        self.map(|g| g.iter().map(|b| b.id().to_string()).collect())
            .unwrap_or_default()
    }

    pub fn list(&self) -> Vec<Arc<dyn AgentBackend>> {
        self.map(|g| g.to_vec()).unwrap_or_default()
    }

    pub fn get(&self, agent_id: &str) -> Option<Arc<dyn AgentBackend>> {
        self.map(|g| g.iter().find(|a| a.id() == agent_id).cloned())?
    }

    pub fn for_skill(&self, skill: &str) -> Option<Arc<dyn AgentBackend>> {
        self.best_for_skill(skill, None)
    }

    pub fn fallback_for_skill(
        &self,
        skill: &str,
        exclude_id: &str,
    ) -> Option<Arc<dyn AgentBackend>> {
        self.best_for_skill(skill, Some(exclude_id))
    }

    pub fn resolve(
        &self,
        target_agent: Option<&str>,
        skill: &str,
    ) -> Result<Arc<dyn AgentBackend>, String> {
        if let Some(id) = target_agent {
            let agent = self
                .get(id)
                .ok_or_else(|| format!("unknown target_agent `{id}`"))?;
            if !agent.config().supports(skill) {
                return Err(format!("agent `{id}` does not support skill `{skill}`"));
            }
            return Ok(agent);
        }
        self.for_skill(skill)
            .ok_or_else(|| format!("no registered agent for skill `{skill}`"))
    }

    pub fn skill_catalog(&self) -> Vec<(String, String)> {
        let Some(g) = self.map(|g| g.to_vec()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for b in g {
            for skill in &b.config().skills {
                if !out.iter().any(|(s, _)| s == skill) {
                    out.push((skill.clone(), b.id().to_string()));
                }
            }
        }
        out
    }

    fn best_for_skill(&self, skill: &str, exclude: Option<&str>) -> Option<Arc<dyn AgentBackend>> {
        self.map(|g| {
            g.iter()
                .filter(|b| b.config().supports(skill) && exclude.is_none_or(|x| b.id() != x))
                .min_by_key(|b| b.config().priority)
                .cloned()
        })?
    }

    fn map<R>(&self, f: impl FnOnce(&[Arc<dyn AgentBackend>]) -> R) -> Option<R> {
        self.agents.read().ok().map(|g| f(&g))
    }
}

/// Build an [`AgentBackend`] adapter from a [`coop_registry::AgentBackendConfig`].
pub fn build_backend(cfg: &coop_registry::AgentBackendConfig) -> Option<Arc<dyn AgentBackend>> {
    use coop_registry::AgentBackendKind;
    match cfg.kind {
        AgentBackendKind::AgentsHttp => Some(Arc::new(
            crate::adapters::lindle::AgentsHttpClient::new(cfg.clone()),
        )),
        AgentBackendKind::Mcp => Some(Arc::new(crate::adapters::mcp::McpClient::new(cfg.clone()))),
        AgentBackendKind::A2aPeer => Some(Arc::new(crate::adapters::peer::A2aPeerClient::new(
            cfg.clone(),
        ))),
        AgentBackendKind::MasHttp => Some(Arc::new(crate::adapters::mas::MasHttpClient::new(
            cfg.clone(),
        ))),
    }
}

/// Extract MCP extension bindings from a [`coop_registry::RegistryConfig`].
pub fn mcp_bindings_from_registry(
    registry: &coop_registry::RegistryConfig,
) -> Vec<crate::card::McpBinding> {
    registry
        .backends
        .iter()
        .filter(|b| b.kind == coop_registry::AgentBackendKind::Mcp)
        .map(|b| crate::card::McpBinding::from_backend(&b.id, &b.base_url))
        .collect()
}

/// Wire backends from Redis/connect config. Empty OK — use Identity-gated `POST /agents/connect`.
///
/// **No upstream health at boot** — Cloud Run must bind `:PORT` quickly. Redis-registered
/// adapters are loaded without `ensure_ready` (that runs on `POST /agents/connect` and
/// `GET /ready`). A dead upstream must not prevent the hub from starting.
pub async fn connect_backends(registry: &coop_registry::RegistryConfig) -> Result<AgentRegistry> {
    let mut connected = Vec::new();
    for cfg in &registry.backends {
        let Some(backend) = build_backend(cfg) else {
            continue;
        };
        tracing::info!(
            id = %cfg.id,
            kind = ?cfg.kind,
            url = %cfg.base_url,
            "loaded agent from registry (health deferred to /ready)"
        );
        connected.push(backend);
    }
    let registry = AgentRegistry::new(connected);
    if registry.is_empty() {
        tracing::warn!(
            "no agents yet — POST /agents/connect with gateway-service-key (or Admin/OIDC/mTLS)"
        );
    }
    Ok(registry)
}
