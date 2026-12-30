//! Result / run read HTTP — schema=2 `coop:result:*` / `coop:run:*` with AuthZ.

use super::scope_gate::require_scope;
use super::AppState;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use coop_domain::{Fleet, Principal, Scope};
use coop_store::StoredRun;
use serde_json::json;

pub async fn get_result(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(task_id): axum::extract::Path<String>,
) -> impl IntoResponse {
    let (principal, _, _) = match require_scope(&s, &headers, Scope::TaskRead, "results.get").await
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(store) = &s.store else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "result store requires Redis (COOP_REDIS_URL)" })),
        )
            .into_response();
    };
    if let Err(e) = s.hub.sync_fleets().await {
        tracing::warn!(error = %e, "fleet sync before result read failed");
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "fleet AuthZ state unavailable" })),
        )
            .into_response();
    }
    match store.get_result(&task_id).await {
        Ok(Some(r)) => {
            if !can_read_result(&principal, &r, &s.fleets.read().expect("fleets")) {
                return (StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden" })))
                    .into_response();
            }
            Json(r).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("unknown result `{task_id}`") })),
        )
            .into_response(),
        Err(e) => {
            tracing::warn!(error = %e, %task_id, "get result failed");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "result store read failed" })),
            )
                .into_response()
        }
    }
}

pub async fn get_run(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(workflow_id): axum::extract::Path<String>,
) -> impl IntoResponse {
    let (principal, _, _) = match require_scope(&s, &headers, Scope::FleetRunRead, "runs.get").await
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(store) = &s.store else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "run store requires Redis (COOP_REDIS_URL)" })),
        )
            .into_response();
    };
    if let Err(e) = s.hub.sync_fleets().await {
        tracing::warn!(error = %e, "fleet sync before run read failed");
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "fleet AuthZ state unavailable" })),
        )
            .into_response();
    }
    match store.get_run(&workflow_id).await {
        Ok(Some(r)) => {
            if !can_read_run(&principal, &r, &s.fleets.read().expect("fleets")) {
                return (StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden" })))
                    .into_response();
            }
            Json(r).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("unknown run `{workflow_id}`") })),
        )
            .into_response(),
        Err(e) => {
            tracing::warn!(error = %e, %workflow_id, "get run failed");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "run store read failed" })),
            )
                .into_response()
        }
    }
}

fn fleet_allows_read(principal: &Principal, fleet_id: &str, fleets: &[Fleet]) -> bool {
    let Some(fleet) = fleets.iter().find(|f| f.id == fleet_id) else {
        return false;
    };
    if !fleet.is_active() {
        return false;
    }
    if principal.has_fleet_scope(fleet_id) {
        return true;
    }
    principal
        .mapped_agent_id()
        .is_some_and(|caller| fleet.contains_active(caller))
}

fn can_read_result(principal: &Principal, r: &coop_store::StoredResult, fleets: &[Fleet]) -> bool {
    if r.principal_id.as_deref() == Some(principal.agent_id.as_str()) {
        return true;
    }
    if let (Some(stored_agent), Some(caller)) = (r.agent_id.as_deref(), principal.mapped_agent_id())
    {
        if stored_agent == caller {
            return true;
        }
    }
    let Some(fleet_id) = r.fleet_id.as_deref() else {
        return false;
    };
    fleet_allows_read(principal, fleet_id, fleets)
}

fn can_read_run(principal: &Principal, r: &StoredRun, fleets: &[Fleet]) -> bool {
    fleet_allows_read(principal, &r.fleet_id, fleets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use coop_domain::{Fleet, FleetAgent, FleetStatus, MemberStatus, Principal, Role};
    use coop_store::{StoredResult, StoredRun};

    fn principal(id: &str, roles: Vec<Role>, fleet_ids: Vec<&str>) -> Principal {
        Principal {
            agent_id: id.into(),
            tenant_id: "t".into(),
            roles,
            fleet_ids: fleet_ids.into_iter().map(str::to_string).collect(),
            status: Default::default(),
            identity_revision: 0,
        }
    }

    fn fleet(id: &str, members: &[&str], status: FleetStatus) -> Fleet {
        let mut f = Fleet::new(id);
        f.status = status;
        for m in members {
            f.upsert_member(FleetAgent::system(*m));
        }
        f
    }

    fn stored_result(
        principal_id: Option<&str>,
        agent_id: Option<&str>,
        fleet_id: Option<&str>,
    ) -> StoredResult {
        StoredResult {
            task_id: "task-1".into(),
            workflow_id: None,
            fleet_id: fleet_id.map(str::to_string),
            tenant_id: Some("t".into()),
            skill: Some("web_search_exa".into()),
            target_agent: Some("exa".into()),
            backend_kind: Some("Mcp".into()),
            principal_id: principal_id.map(str::to_string),
            agent_id: agent_id.map(str::to_string),
            status: "ok".into(),
            assurance: None,
            identity_revision: None,
            fleet_revision: None,
            artifact_name: Some("mcp_web_search_exa".into()),
            mime_type: Some("application/json".into()),
            artifact_json: "{}".into(),
            hops_json: None,
            created_at: 0,
        }
    }

    fn stored_run(fleet_id: &str) -> StoredRun {
        StoredRun {
            workflow_id: "wf-1".into(),
            fleet_id: fleet_id.into(),
            status: "running".into(),
            initiated_by_principal: None,
            initiated_by_agent: None,
            authorization_revision: None,
            updated_at: 0,
        }
    }

    #[test]
    fn result_allows_storing_principal_even_without_fleet() {
        let p = principal("op-1", vec![Role::Operator], vec![]);
        let r = stored_result(Some("op-1"), None, Some("procurement"));
        assert!(can_read_result(&p, &r, &[]));
    }

    #[test]
    fn result_allows_mapped_agent() {
        let p = principal("agent-a", vec![Role::Operator], vec![]);
        let r = stored_result(Some("other"), Some("agent-a"), Some("procurement"));
        assert!(can_read_result(&p, &r, &[]));
    }

    #[test]
    fn result_allows_active_member_of_active_fleet() {
        let p = principal("agent-a", vec![Role::Operator], vec![]);
        let r = stored_result(Some("other"), Some("exa"), Some("procurement"));
        let fleets = [fleet("procurement", &["agent-a"], FleetStatus::Active)];
        assert!(can_read_result(&p, &r, &fleets));
    }

    #[test]
    fn result_denies_member_of_inactive_fleet() {
        let p = principal("agent-a", vec![Role::Operator], vec![]);
        let r = stored_result(Some("other"), Some("exa"), Some("procurement"));
        let fleets = [fleet("procurement", &["agent-a"], FleetStatus::Suspended)];
        assert!(!can_read_result(&p, &r, &fleets));
    }

    #[test]
    fn result_denies_suspended_member() {
        let p = principal("agent-a", vec![Role::Operator], vec![]);
        let r = stored_result(Some("other"), Some("exa"), Some("procurement"));
        let mut f = fleet("procurement", &["agent-a"], FleetStatus::Active);
        f.agents[0].status = MemberStatus::Suspended;
        assert!(!can_read_result(&p, &r, &[f]));
    }

    #[test]
    fn result_allows_scoped_service_on_active_fleet() {
        let p = principal("svc", vec![Role::Service], vec!["procurement"]);
        let r = stored_result(Some("other"), Some("exa"), Some("procurement"));
        let fleets = [fleet("procurement", &[], FleetStatus::Active)];
        assert!(can_read_result(&p, &r, &fleets));
    }

    #[test]
    fn result_denies_scoped_service_on_inactive_fleet() {
        let p = principal("svc", vec![Role::Service], vec!["procurement"]);
        let r = stored_result(Some("other"), Some("exa"), Some("procurement"));
        let fleets = [fleet("procurement", &[], FleetStatus::Archived)];
        assert!(!can_read_result(&p, &r, &fleets));
    }

    #[test]
    fn run_allows_active_member_and_denies_inactive_fleet() {
        let p = principal("agent-a", vec![Role::Operator], vec![]);
        let r = stored_run("procurement");
        let active = [fleet("procurement", &["agent-a"], FleetStatus::Active)];
        let suspended = [fleet("procurement", &["agent-a"], FleetStatus::Suspended)];
        assert!(can_read_run(&p, &r, &active));
        assert!(!can_read_run(&p, &r, &suspended));
    }

    #[test]
    fn run_denies_unrelated_principal() {
        let p = principal("stranger", vec![Role::Operator], vec![]);
        let r = stored_run("procurement");
        let fleets = [fleet("procurement", &["agent-a"], FleetStatus::Active)];
        assert!(!can_read_run(&p, &r, &fleets));
    }
}
