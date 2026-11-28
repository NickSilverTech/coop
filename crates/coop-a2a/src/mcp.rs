//! MCP adapter — opaque `tools/call` with skill as tool name.

use crate::agent_backend::AgentBackend;
use crate::http_base::HttpBackendBase;
use crate::models::{
    completed_task, Artifact, JsonRpcRequest, JsonRpcResponse, Message, Part, Task,
};
use anyhow::{anyhow, bail, Context, Result};
use coop_application::AgentBackendConfig;
use serde_json::{json, Value};

#[derive(Clone)]
pub struct LindleMcpClient {
    base: HttpBackendBase,
}

impl LindleMcpClient {
    pub fn new(cfg: AgentBackendConfig) -> Self {
        Self {
            base: HttpBackendBase::new(cfg),
        }
    }

    async fn forward(&self, skill: &str, message: &Message) -> Result<Task> {
        let args = message.data_value().unwrap_or_else(|| json!({}));
        let data = self.tools_call(skill, args).await?;
        Ok(completed_task(
            skill,
            Artifact {
                name: format!("mcp_{skill}"),
                mime_type: "application/json".into(),
                data,
            },
            Message {
                role: "agent".into(),
                parts: vec![Part::Text {
                    text: format!("MCP tool `{skill}` completed"),
                }],
            },
        ))
    }

    async fn tools_call(&self, name: &str, arguments: Value) -> Result<Value> {
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        });
        let resp = self.post_mcp(&body).await?;
        if let Some(err) = resp.get("error") {
            return Err(anyhow!("MCP tools/call error: {err}"));
        }
        Ok(resp.get("result").cloned().unwrap_or(resp))
    }

    async fn post_mcp(&self, body: &Value) -> Result<Value> {
        let url = if self.base.cfg.base_url.ends_with("/mcp") {
            self.base.cfg.base_url.clone()
        } else {
            format!("{}/mcp", self.base.cfg.base_url)
        };

        let resp = self
            .base
            .authed(self.base.http.post(&url))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("X-Tenant-ID", &self.base.cfg.default_tenant_id)
            .json(body)
            .send()
            .await
            .with_context(|| format!("POST {url}"))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(anyhow!("MCP {url} → HTTP {status}: {text}"));
        }
        if text.is_empty() {
            return Ok(json!({ "ok": true }));
        }
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            return Ok(v);
        }
        for line in text.lines() {
            if let Some(data) = line.trim().strip_prefix("data:") {
                if let Ok(v) = serde_json::from_str::<Value>(data.trim()) {
                    return Ok(v);
                }
            }
        }
        Err(anyhow!("MCP decode failed: {text}"))
    }
}

impl AgentBackend for LindleMcpClient {
    fn config(&self) -> &AgentBackendConfig {
        self.base.config()
    }

    fn ensure_ready(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + '_>> {
        Box::pin(async move {
            let body = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "coop-gateway", "version": "0.1.0" }
                }
            });
            let resp = self.post_mcp(&body).await.context("MCP initialize")?;
            if resp.get("error").is_some() {
                bail!("MCP initialize error: {resp}");
            }
            tracing::info!(
                id = %self.base.cfg.id,
                url = %self.base.cfg.base_url,
                "Mcp backend connected"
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
