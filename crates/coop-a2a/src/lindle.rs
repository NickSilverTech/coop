//! AgentsHttp adapter — opaque skill forward to `/agents/{skill}`.

use crate::agent_backend::AgentBackend;
use crate::http_base::HttpBackendBase;
use crate::models::{
    completed_task, Artifact, JsonRpcRequest, JsonRpcResponse, Message, Part, Task,
};
use anyhow::Result;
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
        let data = self.base.post_json(&path, &body).await?;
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
}

pub type LindleAgentsClient = LindleOrleansClient;

impl AgentBackend for LindleOrleansClient {
    fn config(&self) -> &AgentBackendConfig {
        self.base.config()
    }

    fn ensure_ready(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + '_>> {
        Box::pin(async move { self.base.ensure_ready("AgentsHttp backend connected").await })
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
