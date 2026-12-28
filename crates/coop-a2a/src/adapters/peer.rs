//! A2A peer adapter — forwards JSON-RPC to another agent.

use super::client::A2aClient;
use crate::agent_backend::AgentBackend;
use crate::models::{JsonRpcRequest, JsonRpcResponse};
use crate::observability::{observe_child, SpanAttrs};
use anyhow::{bail, Context, Result};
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
        if !self.cfg.supports(skill) {
            bail!("agent `{}` does not support skill `{skill}`", self.cfg.id);
        }
        let attrs = SpanAttrs {
            metadata: json!({
                "backend.kind": "a2a_peer",
                "agent_id": self.cfg.id,
                "skill": skill,
            }),
            input: Some(json!({ "skill": skill, "peer": self.cfg.id })),
            tags: vec!["peer".into()],
            ..Default::default()
        };
        observe_child("peer.dispatch", attrs, |sink| async move {
            let mut forward = req.clone();
            if let Some(obj) = forward.params.as_object_mut() {
                obj.insert("skill".into(), json!(skill));
            }
            match self
                .a2a
                .forward_rpc(&forward)
                .await
                .with_context(|| format!("forward to `{}`", self.cfg.id))
            {
                Ok(resp) => {
                    sink.set_output_with(|| {
                        json!({
                            "peer": self.cfg.id,
                            "response": resp.clone(),
                        })
                    });
                    Ok(resp)
                }
                Err(e) => {
                    sink.set_error(e.to_string());
                    Err(e)
                }
            }
        })
        .await
    }
}
