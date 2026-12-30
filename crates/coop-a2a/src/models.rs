//! Re-export A2A models + JSON-RPC envelope types for the gateway.

pub use coop_domain::{
    completed_task, task_with_status, Artifact, Message, Part, Task, TaskStatus,
};

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: String,
    pub method: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
}

impl JsonRpcResponse {
    pub fn ok(id: impl Into<String>, result: serde_json::Value) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            id: id.into(),
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: impl Into<String>, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            id: id.into(),
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

pub fn auth_failure(msg: &str) -> (StatusCode, i32) {
    let lower = msg.to_ascii_lowercase();
    // AuthN denials before dependency/503 classification (revoked key / disabled principal).
    if lower.contains("credential_invalid")
        || lower.contains("principal_disabled")
        || lower.contains("missing credentials")
        || lower.contains("invalid credentials")
        || lower.contains("unauthenticated")
        || lower.contains("untrusted mtls")
        || lower.contains("conflicting credentials")
        || lower.contains("jwt validation")
        || lower.contains("identity_mapping_missing")
    {
        (StatusCode::UNAUTHORIZED, -32001)
    } else if lower.contains("identity unavailable")
        || lower.contains("redis")
        || lower.contains("connection")
    {
        (StatusCode::SERVICE_UNAVAILABLE, -32004)
    } else {
        (StatusCode::FORBIDDEN, -32003)
    }
}

/// Parse A2A `params.message` into a [`Message`] (empty user message if missing).
pub fn message_from_params(params: &serde_json::Value) -> Message {
    serde_json::from_value(
        params
            .get("message")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    )
    .unwrap_or(Message {
        role: "user".into(),
        parts: vec![],
    })
}

/// Emit an application audit log for an authorization decision.
pub fn audit_decision(event: &str, d: &coop_domain::AuthorizationDecision) {
    let reason = d.reason.map(|r| r.as_str());
    if d.allowed {
        tracing::info!(
            event, allowed = true, principal_id = %d.principal_id, agent_id = ?d.agent_id,
            fleet_id = ?d.fleet_id, fleet_revision = ?d.fleet_revision,
            identity_revision = ?d.identity_revision, assurance = %d.assurance.as_str(),
            permissions = ?d.permissions_checked, "authz.decision"
        );
    } else {
        tracing::warn!(
            event, allowed = false, reason = ?reason, principal_id = %d.principal_id,
            agent_id = ?d.agent_id, fleet_id = ?d.fleet_id, fleet_revision = ?d.fleet_revision,
            identity_revision = ?d.identity_revision, assurance = %d.assurance.as_str(),
            permissions = ?d.permissions_checked, "authz.decision"
        );
    }
}
