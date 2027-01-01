//! Hop result persistence (`coop:result:*`) and `coop_trust` response envelope.

use super::{require_redis, AuthContext};
use crate::models::{message_from_params, JsonRpcRequest, JsonRpcResponse};
use coop_domain::AuthorizationDecision;
use coop_store::CoopStore;
use std::sync::Arc;

pub(super) fn message_data_tenant(req: &JsonRpcRequest) -> Option<String> {
    let data = message_from_params(&req.params).data_value()?;
    coop_domain::tenant_from_data(&data)
        .or_else(|| data.get("data").and_then(coop_domain::tenant_from_data))
}

const WORKFLOW_ID_KEYS: &[&str] = &["workflow_id", "workflowId", "run_id", "runId"];

/// Call context grouped for [`persist_result`].
pub(super) struct PersistMeta<'a> {
    pub auth: &'a AuthContext,
    pub skill: &'a str,
    pub target_id: &'a str,
    pub backend_kind: &'a str,
    pub fleet_decision: &'a AuthorizationDecision,
}

fn first_str(obj: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        obj.get(*k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    })
}

fn result_str(resp: &JsonRpcResponse, pointer: &str) -> Option<String> {
    resp.result
        .as_ref()
        .and_then(|r| r.pointer(pointer))
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

fn message_data_field(req: &JsonRpcRequest, keys: &[&str]) -> Option<String> {
    let data = message_from_params(&req.params).data_value()?;
    first_str(&data, keys).or_else(|| data.get("data").and_then(|d| first_str(d, keys)))
}

fn derive_status(resp: &JsonRpcResponse) -> &'static str {
    let artifact_data = resp
        .result
        .as_ref()
        .and_then(|r| r.pointer("/artifact/data"));
    if resp.error.is_some()
        || artifact_data
            .and_then(|d| d.get("ok"))
            .and_then(|v| v.as_bool())
            == Some(false)
    {
        "error"
    } else if artifact_data
        .and_then(|d| d.get("partial"))
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        "partial"
    } else {
        "ok"
    }
}

/// Best-effort hop persistence (`coop:run:*` or standalone `coop:result:*`). Soft-fail unless Redis is required.
pub(super) fn persist_result(
    store: Option<&Arc<CoopStore>>,
    meta: PersistMeta<'_>,
    req: &JsonRpcRequest,
    resp: &JsonRpcResponse,
) {
    let Some(store) = store else {
        return;
    };
    let artifact_json = if let Some(err) = &resp.error {
        serde_json::json!({"code": err.code, "message": err.message}).to_string()
    } else {
        resp.result
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_else(|| "{}".into())
    };
    let workflow_id = message_data_field(req, WORKFLOW_ID_KEYS).or_else(|| {
        resp.result
            .as_ref()
            .and_then(|r| r.pointer("/artifact/data"))
            .and_then(|d| first_str(d, WORKFLOW_ID_KEYS))
    });
    let stored = coop_store::StoredResult {
        task_id: resp.id.clone(),
        workflow_id,
        fleet_id: meta.fleet_decision.fleet_id.clone(),
        tenant_id: result_str(resp, "/coop_trust/tenant_id"),
        skill: Some(meta.skill.to_string()),
        target_agent: Some(meta.target_id.to_string()),
        backend_kind: Some(meta.backend_kind.to_string()),
        principal_id: Some(meta.auth.principal.agent_id.clone()),
        agent_id: meta.auth.principal.mapped_agent_id().map(str::to_string),
        status: derive_status(resp).into(),
        assurance: Some(meta.auth.trust.as_str().to_string()),
        identity_revision: Some(meta.auth.principal.identity_revision),
        fleet_revision: meta.fleet_decision.fleet_revision,
        artifact_name: result_str(resp, "/artifact/name"),
        mime_type: result_str(resp, "/artifact/mime_type"),
        hops_json: coop_domain::hops_summary_json(&artifact_json),
        artifact_json,
        created_at: crate::unix_millis(),
    };
    let store = store.clone();
    tokio::spawn(async move {
        if let Err(e) = store.put_result(&stored).await {
            if require_redis() {
                tracing::error!(error = %e, "result persist failed (redis required)");
            } else {
                tracing::debug!(error = %e, "result persist skipped");
            }
        }
    });
}

pub(super) fn attach_trust(
    resp: &mut JsonRpcResponse,
    auth: &AuthContext,
    target_agent: &str,
    req: &JsonRpcRequest,
) {
    let Some(obj) = resp.result.as_mut().and_then(|r| r.as_object_mut()) else {
        return;
    };
    let data_tenant = message_data_tenant(req);
    let principal_tenant = auth.principal.tenant_id.trim();
    let tenant_id =
        if principal_tenant.is_empty() || principal_tenant.eq_ignore_ascii_case("shared") {
            data_tenant
                .clone()
                .unwrap_or_else(|| auth.principal.tenant_id.clone())
        } else {
            auth.principal.tenant_id.clone()
        };
    obj.insert(
        "coop_trust".into(),
        serde_json::json!({
            "band": auth.trust.as_str(),
            "assurance": auth.trust.as_str(),
            "proof": auth.proof.as_str(),
            "agent_id": auth.principal.agent_id,
            "tenant_id": tenant_id,
            "principal_tenant_id": auth.principal.tenant_id,
            "data_tenant_id": data_tenant,
            "target_agent": target_agent,
        }),
    );
}
