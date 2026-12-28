//! Hop result persistence (`coop:result:*`) and `coop_trust` response envelope.

use super::{require_redis, AuthContext};
use crate::models::{message_from_params, JsonRpcRequest, JsonRpcResponse};
use coop_domain::AuthorizationDecision;
use coop_store::CoopStore;
use std::sync::Arc;

pub(super) fn message_data_tenant(req: &JsonRpcRequest) -> Option<String> {
    let data = message_from_params(&req.params).data_value()?;
    coop_recipes::tenant_from_data(&data)
        .or_else(|| data.get("data").and_then(coop_recipes::tenant_from_data))
}

/// Best-effort hop persistence (`coop:result:*`). Soft-fail unless Redis is required.
pub(super) fn persist_result(
    store: Option<&Arc<CoopStore>>,
    auth: &AuthContext,
    skill: &str,
    target_id: &str,
    fleet_decision: &AuthorizationDecision,
    resp: &JsonRpcResponse,
) {
    let Some(store) = store else {
        return;
    };
    let status = if resp.error.is_some()
        || resp
            .result
            .as_ref()
            .and_then(|r| r.pointer("/artifact/data/ok"))
            .and_then(|v| v.as_bool())
            == Some(false)
    {
        "error"
    } else if resp
        .result
        .as_ref()
        .and_then(|r| r.pointer("/artifact/data/partial"))
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        "partial"
    } else {
        "ok"
    };
    let artifact_json = if let Some(err) = &resp.error {
        serde_json::json!({"code": err.code, "message": err.message}).to_string()
    } else {
        resp.result
            .as_ref()
            .map(|v| v.to_string())
            .unwrap_or_else(|| "{}".into())
    };
    let created_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let hops_json = coop_recipes::hops_summary_json(&artifact_json);
    let stored = coop_store::StoredResult {
        task_id: resp.id.clone(),
        fleet_id: fleet_decision.fleet_id.clone(),
        skill: Some(skill.to_string()),
        target_agent: Some(target_id.to_string()),
        principal_id: Some(auth.principal.agent_id.clone()),
        agent_id: auth.principal.mapped_agent_id().map(str::to_string),
        status: status.into(),
        assurance: Some(auth.trust.as_str().to_string()),
        identity_revision: Some(auth.principal.identity_revision),
        fleet_revision: fleet_decision.fleet_revision,
        artifact_json,
        hops_json,
        created_at,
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
