//! A2A peer adapter — forwards JSON-RPC to another agent.

use super::client::A2aClient;
use crate::agent_backend::AgentBackend;
use crate::models::{JsonRpcRequest, JsonRpcResponse};
use anyhow::{Context, Result};
use coop_registry::AgentBackendConfig;
use serde_json::json;

pub struct A2aPeerClient {
    cfg: AgentBackendConfig,
    a2a: A2aClient,
}

impl A2aPeerClient {
    pub fn new(cfg: AgentBackendConfig) -> Self {
        let a2a = A2aClient::new(&cfg.base_url, &cfg.auth_secret);
        Self { cfg, a2a }
    }
}

#[async_trait::async_trait]
impl AgentBackend for A2aPeerClient {
    fn config(&self) -> &AgentBackendConfig {
        &self.cfg
    }

    async fn ensure_ready(&self) -> Result<()> {
        self.a2a.get_agent_card().await.context("peer agent card")?;
        tracing::info!(id = %self.cfg.id, url = %self.cfg.base_url, "A2aPeer connected");
        Ok(())
    }

    async fn dispatch_skill(&self, skill: &str, req: &JsonRpcRequest) -> Result<JsonRpcResponse> {
        let input = json!({ "skill": skill, "peer": self.cfg.id });
        super::dispatch_observed(
            &self.cfg,
            "a2a_peer",
            "peer.dispatch",
            skill,
            input,
            |sink| async move {
                let mut forward = req.clone();
                if let Some(obj) = forward.params.as_object_mut() {
                    obj.insert("skill".into(), json!(skill));
                }
                let resp = self
                    .a2a
                    .forward_rpc(&forward)
                    .await
                    .with_context(|| format!("forward to `{}`", self.cfg.id))?;
                sink.set_output_with(|| {
                    json!({
                        "peer": self.cfg.id,
                        "response": resp.clone(),
                    })
                });
                Ok(resp)
            },
        )
        .await
    }
}
