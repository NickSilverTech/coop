//! AgentsHttp adapter — opaque skill forward to `/agents/{skill}`.

use crate::agent_backend::AgentBackend;
use crate::http_base::HttpBackendBase;
use crate::models::{
    completed_task, Artifact, JsonRpcRequest, JsonRpcResponse, Message, Part, Task,
};
use anyhow::{anyhow, bail, Context, Result};
use coop_application::AgentBackendConfig;
use serde_json::{json, Value};

#[derive(Clone)]
pub struct LindleOrleansClient {
    base: HttpBackendBase,
}

impl LindleOrleansClient {
    pub fn new(cfg: AgentBackendConfig) -> Self {
        Self {
            base: HttpBackendBase::new(cfg),
        }
    }

    async fn forward(&self, skill: &str, message: &Message) -> Result<Task> {
        let payload = message.data_value().unwrap_or_else(|| json!({}));
        let body = json!({
            "tenantId": self.base.cfg.default_tenant_id,
            "skill": skill,
            "message": payload,
        });
        let path = format!("/agents/{skill}");
        let data = self.post_json(&path, &body).await?;
        Ok(completed_task(
            skill,
            Artifact {
                name: format!("agents_http_{skill}"),
                mime_type: "application/json".into(),
                data,
            },
            Message {
                role: "agent".into(),
                parts: vec![Part::Text {
                    text: format!("AgentsHttp `{skill}` completed"),
                }],
            },
        ))
    }

    async fn post_json(&self, path: &str, body: &Value) -> Result<Value> {
        let url = format!("{}{path}", self.base.cfg.base_url);
        let resp = self
            .base
            .authed(self.base.http.post(&url))
            .json(body)
            .send()
            .await
            .with_context(|| format!("POST {path}"))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(anyhow!("backend {path} → HTTP {status}: {text}"));
        }
        if text.is_empty() {
            return Ok(json!({ "ok": true }));
        }
        serde_json::from_str(&text).with_context(|| format!("decode {path} body"))
    }
}

pub type LindleAgentsClient = LindleOrleansClient;

impl AgentBackend for LindleOrleansClient {
    fn config(&self) -> &AgentBackendConfig {
        self.base.config()
    }

    fn ensure_ready(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + '_>> {
        Box::pin(async move {
            let resp = self
                .base
                .health_get()
                .await
                .context("backend health request")?;
            if !resp.status().is_success() {
                bail!(
                    "agent backend `{}` not ready at {} (health HTTP {})",
                    self.base.cfg.id,
                    self.base.cfg.base_url,
                    resp.status()
                );
            }
            tracing::info!(
                id = %self.base.cfg.id,
                url = %self.base.cfg.base_url,
                "AgentsHttp backend connected"
            );
            Ok(())
        })
    }

    fn dispatch_skill<'a>(
        &'a self,
        skill: &'a str,
        req: &'a JsonRpcRequest,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<JsonRpcResponse>> + Send + 'a>>
    {
        Box::pin(async move {
            let message: Message =
                serde_json::from_value(req.params.get("message").cloned().unwrap_or(Value::Null))
                    .unwrap_or(Message {
                        role: "user".into(),
                        parts: vec![],
                    });
            let task = self.forward(skill, &message).await?;
            Ok(JsonRpcResponse::ok(req.id.clone(), json!(task)))
        })
    }
}
