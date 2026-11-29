//! MultiAgentSystem FastAPI — [`AgentBackendKind::MasHttp`] adapter.

use crate::agent_backend::AgentBackend;
use crate::http_base::HttpBackendBase;
use crate::models::{
    completed_task, Artifact, JsonRpcRequest, JsonRpcResponse, Message, Part, Task,
};
use anyhow::{bail, Result};
use coop_application::AgentBackendConfig;
use serde_json::{json, Value};

#[derive(Clone)]
pub struct MasHttpClient {
    base: HttpBackendBase,
}

impl MasHttpClient {
    pub fn new(cfg: AgentBackendConfig) -> Self {
        Self {
            base: HttpBackendBase::new(cfg),
        }
    }

    /// Split payload: optional `$query` / `$body`, else GET→query, POST→query+body
    /// (query covers FastAPI `Query` params on POST endpoints like groupChat/vote).
    fn split_payload(method: &str, payload: &Value) -> (Option<Value>, Option<Value>) {
        if let Some(obj) = payload.as_object() {
            if obj.contains_key("$query") || obj.contains_key("$body") {
                let q = obj.get("$query").cloned();
                let b = obj.get("$body").cloned();
                return (q, b);
            }
        }
        match method {
            "GET" => (Some(payload.clone()), None),
            _ => (Some(payload.clone()), Some(payload.clone())),
        }
    }

    async fn forward(&self, skill: &str, message: &Message) -> Result<Task> {
        let method = self.base.cfg.http_method.trim().to_uppercase();
        let path = self.base.cfg.http_path.trim();
        if method.is_empty() || path.is_empty() {
            bail!(
                "MAS agent `{}` missing http_method/http_path",
                self.base.cfg.id
            );
        }
        let payload = message.data_value().unwrap_or_else(|| json!({}));
        let (query, body) = Self::split_payload(&method, &payload);
        let data = self
            .base
            .request_json(&method, path, query.as_ref(), body.as_ref())
            .await?;
        Ok(completed_task(
            skill,
            Artifact {
                name: format!("mas_{}_{skill}", self.base.cfg.id),
                mime_type: "application/json".into(),
                data,
            },
            Message {
                role: "agent".into(),
                parts: vec![Part::Text {
                    text: format!("MAS `{}` `{skill}` completed", self.base.cfg.id),
                }],
            },
        ))
    }
}

impl AgentBackend for MasHttpClient {
    fn config(&self) -> &AgentBackendConfig {
        self.base.config()
    }

    fn ensure_ready(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + '_>> {
        Box::pin(async move { self.base.ensure_ready("MAS backend connected").await })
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
