//! Fleet Temporal HTTP facade — AuthZ + run persistence; Temporal client lives in `coop-temporal`.

use crate::http::{json_error, AppState};
use crate::hub::HubService;
use crate::models::audit_decision;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use coop_temporal::{
    describe_fleet_run, signal_fleet_run, start_fleet_run, FleetRunError, FleetSignalBody,
    FleetStartBody,
};
use serde_json::{json, Value};

pub use coop_temporal::TemporalConfig;

pub async fn fleet_start(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(fleet_id): Path<String>,
    Json(body): Json<FleetStartBody>,
) -> impl IntoResponse {
    let (principal, decision) =
        match require_fleet_op(&s, &headers, &fleet_id, coop_domain::Scope::FleetRunStart).await {
            Ok(v) => v,
            Err(resp) => return *resp,
        };
    let workflow = body.workflow.clone();
    let security = run_security_metadata(&principal, &fleet_id, decision.fleet_revision);
    match start_fleet_run(&s.temporal, &fleet_id, body, security.clone()).await {
        Ok(workflow_id) => {
            persist_run_start(
                &s.hub,
                &workflow_id,
                &fleet_id,
                &principal.agent_id,
                decision.fleet_revision,
            );
            Json(json!({
                "ok": true,
                "fleetId": fleet_id,
                "workflowId": workflow_id,
                "workflow": workflow,
                "skills": ["fleet.start", "fleet.signal", "fleet.status"],
                "security": security,
            }))
            .into_response()
        }
        Err(FleetRunError::BadRequest(body)) => {
            (StatusCode::BAD_REQUEST, Json(body)).into_response()
        }
        Err(FleetRunError::Upstream(msg)) => json_error(StatusCode::BAD_GATEWAY, msg),
    }
}

pub async fn fleet_signal(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((fleet_id, workflow_id)): Path<(String, String)>,
    Json(mut body): Json<FleetSignalBody>,
) -> impl IntoResponse {
    let (principal, _decision) =
        match require_fleet_op(&s, &headers, &fleet_id, coop_domain::Scope::FleetRunSignal).await {
            Ok(v) => v,
            Err(resp) => return *resp,
        };
    if let Err(msg) = ensure_workflow_in_fleet(&workflow_id, &fleet_id) {
        return json_error(StatusCode::FORBIDDEN, msg);
    }
    body.actor = match bind_signal_actor(&principal, &fleet_id, &body.actor) {
        Ok(a) => a,
        Err(msg) => return json_error(StatusCode::FORBIDDEN, msg),
    };
    match signal_fleet_run(&workflow_id, body).await {
        Ok(res) => Json(res).into_response(),
        Err(e) => json_error(StatusCode::BAD_GATEWAY, format!("{e}")),
    }
}

pub async fn fleet_status(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((fleet_id, workflow_id)): Path<(String, String)>,
) -> impl IntoResponse {
    if let Err(resp) =
        require_fleet_op(&s, &headers, &fleet_id, coop_domain::Scope::FleetRunRead).await
    {
        return *resp;
    }
    if let Err(msg) = ensure_workflow_in_fleet(&workflow_id, &fleet_id) {
        return json_error(StatusCode::FORBIDDEN, msg);
    }
    match describe_fleet_run(&workflow_id).await {
        Ok(res) => Json(res).into_response(),
        Err(e) => json_error(StatusCode::BAD_GATEWAY, format!("{e}")),
    }
}

async fn require_fleet_op(
    s: &AppState,
    headers: &HeaderMap,
    fleet_id: &str,
    scope: coop_domain::Scope,
) -> Result<(coop_domain::Principal, coop_domain::AuthorizationDecision), Box<Response>> {
    let (principal, evidence, _decision) =
        crate::http::authorize_scope(&s.auth, headers, scope, "fleet.run.scope")
            .await
            .map_err(Box::new)?;
    match s
        .hub
        .check_fleet_member(&principal, fleet_id, evidence.assurance)
        .await
    {
        Ok(decision) => {
            audit_decision("fleet.run", &decision);
            Ok((principal, decision))
        }
        Err(e) => Err(Box::new(json_error(e.http_status(), e.to_string()))),
    }
}

fn persist_run_start(
    hub: &HubService,
    workflow_id: &str,
    fleet_id: &str,
    principal_id: &str,
    fleet_revision: Option<u64>,
) {
    let Some(store) = hub.store().cloned() else {
        return;
    };
    let updated_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let run = coop_store::StoredRun {
        workflow_id: workflow_id.to_string(),
        fleet_id: fleet_id.to_string(),
        status: "running".into(),
        initiated_by_principal: Some(principal_id.to_string()),
        initiated_by_agent: Some(principal_id.to_string()),
        authorization_revision: fleet_revision,
        updated_at,
    };
    tokio::spawn(async move {
        if let Err(e) = store.put_run(&run).await {
            tracing::debug!(error = %e, "run persist skipped");
        }
    });
}

fn ensure_workflow_in_fleet(workflow_id: &str, fleet_id: &str) -> Result<(), String> {
    let prefix = format!("proc:{fleet_id}:");
    if workflow_id.starts_with(&prefix) {
        Ok(())
    } else {
        Err(format!(
            "workflow_fleet_mismatch: `{workflow_id}` is not bound to fleet `{fleet_id}`"
        ))
    }
}

fn bind_signal_actor(
    principal: &coop_domain::Principal,
    fleet_id: &str,
    body_actor: &str,
) -> Result<String, String> {
    if principal.has_fleet_scope(fleet_id) {
        return Ok(body_actor.to_string());
    }
    let caller = principal
        .mapped_agent_id()
        .ok_or_else(|| "identity_mapping_missing: signal requires agent mapping".to_string())?;
    if body_actor != caller {
        return Err(format!(
            "actor `{body_actor}` must equal caller `{caller}` (body agent_id is not authoritative)"
        ));
    }
    Ok(caller.to_string())
}

fn run_security_metadata(
    principal: &coop_domain::Principal,
    fleet_id: &str,
    fleet_revision: Option<u64>,
) -> Value {
    json!({
        "fleet_id": fleet_id,
        "initiated_by_principal": principal.agent_id,
        "initiated_by_agent": principal.mapped_agent_id(),
        "authorization_revision": {
            "identity_revision": principal.identity_revision,
            "fleet_revision": fleet_revision,
        },
    })
}
