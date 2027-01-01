//! Execution & telemetry records — `coop:audit:events`, `coop:result:*`, `coop:run:*`.

use crate::keys;
use crate::store::CoopStore;
use anyhow::{Context, Result};
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

/// Approximate stream trim (ops-tuned default from PLAN_REDIS).
const AUDIT_MAXLEN: usize = 100_000;

#[derive(Debug, Clone, Default)]
pub struct AuditEvent {
    pub actor_id: String,
    pub action: String,
    pub request_id: Option<String>,
    pub fleet_id: Option<String>,
    pub target_agent_id: Option<String>,
    pub prev_rev: Option<u64>,
    pub new_rev: Option<u64>,
    pub identity_revision: Option<u64>,
    pub denial_reason: Option<String>,
    pub payload_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredResult {
    pub task_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_id: Option<String>,
    pub fleet_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tenant_id: Option<String>,
    pub skill: Option<String>,
    pub target_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend_kind: Option<String>,
    pub principal_id: Option<String>,
    pub agent_id: Option<String>,
    pub status: String,
    pub assurance: Option<String>,
    pub identity_revision: Option<u64>,
    pub fleet_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    pub artifact_json: String,
    /// Compact hop table for `procurement.sequence` (id / target_agent / skill / status).
    pub hops_json: Option<String>,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredRun {
    pub workflow_id: String,
    pub fleet_id: String,
    pub status: String,
    pub initiated_by_principal: Option<String>,
    pub initiated_by_agent: Option<String>,
    pub authorization_revision: Option<u64>,
    pub updated_at: u64,
}

fn infer_workflow_name(workflow_id: &str) -> Option<&'static str> {
    let mut parts = workflow_id.split(':');
    if parts.next() != Some("proc") {
        return None;
    }
    let _fleet = parts.next()?;
    let kind = parts.next()?;
    parts.next()?; // require at least 4 segments
    match kind {
        "contract" => Some("ContractPipeline"),
        "onboard" => Some("TenantOnboarding"),
        "prepilot" => Some("PrePilotAnalysis"),
        _ => None,
    }
}

fn arg_opt<T: redis::ToRedisArgs>(cmd: &mut redis::Cmd, field: &str, val: Option<T>) {
    if let Some(v) = val {
        cmd.arg(field).arg(v);
    }
}

impl CoopStore {
    // ── Audit ──────────────────────────────────────────────────────────

    pub async fn append_audit(&self, event: &AuditEvent) -> Result<String> {
        let mut conn = self.manager();
        let event_id = Uuid::new_v4().to_string();
        let ts = crate::now_millis();
        let mut cmd = redis::cmd("XADD");
        cmd.arg(keys::audit_events())
            .arg("MAXLEN")
            .arg("~")
            .arg(AUDIT_MAXLEN)
            .arg("*")
            .arg("event_id")
            .arg(&event_id)
            .arg("ts")
            .arg(&ts)
            .arg("actor_id")
            .arg(&event.actor_id)
            .arg("action")
            .arg(&event.action);
        arg_opt(&mut cmd, "request_id", event.request_id.as_deref());
        arg_opt(&mut cmd, "fleet_id", event.fleet_id.as_deref());
        arg_opt(
            &mut cmd,
            "target_agent_id",
            event.target_agent_id.as_deref(),
        );
        arg_opt(&mut cmd, "prev_rev", event.prev_rev);
        arg_opt(&mut cmd, "new_rev", event.new_rev);
        arg_opt(&mut cmd, "identity_revision", event.identity_revision);
        arg_opt(&mut cmd, "denial_reason", event.denial_reason.as_deref());
        arg_opt(&mut cmd, "payload_json", event.payload_json.as_deref());
        let stream_id: String = cmd
            .query_async(&mut conn)
            .await
            .context("XADD coop:audit:events")?;
        Ok(stream_id)
    }

    // ── Results (one folder per workflow run, or standalone result key) ─

    pub async fn put_result(&self, result: &StoredResult) -> Result<()> {
        let mut conn = self.manager();
        let mut pipe = redis::pipe();

        // When part of a workflow run, group all steps under one self-describing folder:
        //   coop:run:{fleet}:{tenant}:{workflow_id}        (HASH: run metadata)
        //   coop:run:{fleet}:{tenant}:{workflow_id}:steps  (HASH: task_id -> full JSON incl. artifact)
        if let Some(wf) = result.workflow_id.as_deref().filter(|s| !s.is_empty()) {
            let fleet = result.fleet_id.as_deref().unwrap_or("default");
            let tenant = result.tenant_id.as_deref().unwrap_or("shared");
            let run_key = keys::run_folder(fleet, tenant, wf);
            let steps_key = keys::run_folder_steps(fleet, tenant, wf);
            let step_label = result
                .skill
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&result.task_id);
            let step_field = format!("{:013}:{step_label}:{}", result.created_at, result.task_id);
            let step_json = serde_json::to_string(result)?;
            let mut hset = redis::cmd("HSET");
            hset.arg(&run_key)
                .arg("workflow_id")
                .arg(wf)
                .arg("status")
                .arg(&result.status)
                .arg("updated_at")
                .arg(result.created_at);
            if let Some(wf_name) = infer_workflow_name(wf) {
                hset.arg("workflow_name").arg(wf_name);
            }
            if let Some(fleet) = result.fleet_id.as_deref().filter(|s| !s.is_empty()) {
                hset.arg("fleet_id").arg(fleet);
            }
            if let Some(tenant) = result.tenant_id.as_deref().filter(|s| !s.is_empty()) {
                hset.arg("tenant_id").arg(tenant);
            }
            if let Some(agent) = result.target_agent.as_deref().filter(|s| !s.is_empty()) {
                hset.arg("last_agent").arg(agent);
            }
            if let Some(kind) = result.backend_kind.as_deref().filter(|s| !s.is_empty()) {
                hset.arg("last_backend").arg(kind);
            }
            pipe.add_command(hset);
            pipe.hset(&steps_key, step_field, step_json);
            if let Some(ttl) = self.result_ttl_secs() {
                let ttl = ttl as i64;
                pipe.expire(&run_key, ttl);
                pipe.expire(&steps_key, ttl);
            }
            pipe.query_async::<()>(&mut conn)
                .await
                .context("put workflow step result")?;
            return Ok(());
        }

        // Standalone /a2a call (no workflow_id): metadata Hash + raw JSON payload key(s).
        let meta_key = keys::result(&result.task_id);
        let artifact_key = keys::result_artifact(&result.task_id);
        let hops_key = keys::result_hops(&result.task_id);

        let mut fields: Vec<(&str, String)> = vec![
            ("task_id", result.task_id.clone()),
            ("status", result.status.clone()),
            ("created_at", result.created_at.to_string()),
            ("has_hops", result.hops_json.is_some().to_string()),
        ];
        let opt_fields = [
            ("fleet_id", result.fleet_id.as_deref()),
            ("tenant_id", result.tenant_id.as_deref()),
            ("skill", result.skill.as_deref()),
            ("target_agent", result.target_agent.as_deref()),
            ("backend_kind", result.backend_kind.as_deref()),
            ("principal_id", result.principal_id.as_deref()),
            ("agent_id", result.agent_id.as_deref()),
            ("assurance", result.assurance.as_deref()),
            ("artifact_name", result.artifact_name.as_deref()),
            ("mime_type", result.mime_type.as_deref()),
        ];
        for (k, v) in opt_fields {
            if let Some(val) = v.filter(|s| !s.is_empty()) {
                fields.push((k, val.to_string()));
            }
        }
        if let Some(rev) = result.identity_revision {
            fields.push(("identity_revision", rev.to_string()));
        }
        if let Some(rev) = result.fleet_revision {
            fields.push(("fleet_revision", rev.to_string()));
        }

        let mut hset = redis::cmd("HSET");
        hset.arg(&meta_key);
        for (k, v) in &fields {
            hset.arg(*k).arg(v);
        }
        pipe.add_command(hset);
        pipe.set(&artifact_key, &result.artifact_json);
        if let Some(hops) = &result.hops_json {
            pipe.set(&hops_key, hops);
        }
        if let Some(ttl) = self.result_ttl_secs() {
            let ttl = ttl as i64;
            pipe.expire(&meta_key, ttl);
            pipe.expire(&artifact_key, ttl);
            if result.hops_json.is_some() {
                pipe.expire(&hops_key, ttl);
            }
        }

        pipe.query_async::<()>(&mut conn)
            .await
            .context("put hybrid result")?;
        Ok(())
    }

    pub async fn get_result(&self, task_id: &str) -> Result<Option<StoredResult>> {
        let mut conn = self.manager();
        let (meta, artifact_json, hops_json): (
            HashMap<String, String>,
            Option<String>,
            Option<String>,
        ) = redis::pipe()
            .hgetall(keys::result(task_id))
            .get(keys::result_artifact(task_id))
            .get(keys::result_hops(task_id))
            .query_async(&mut conn)
            .await
            .context("get hybrid result")?;
        if meta.is_empty() {
            return Ok(None);
        }
        let get_opt = |k: &str| meta.get(k).cloned();
        let get_u64 = |k: &str| meta.get(k).and_then(|v| v.parse::<u64>().ok());
        Ok(Some(StoredResult {
            task_id: get_opt("task_id").unwrap_or_else(|| task_id.to_string()),
            workflow_id: get_opt("workflow_id"),
            fleet_id: get_opt("fleet_id"),
            tenant_id: get_opt("tenant_id"),
            skill: get_opt("skill"),
            target_agent: get_opt("target_agent"),
            backend_kind: get_opt("backend_kind"),
            principal_id: get_opt("principal_id"),
            agent_id: get_opt("agent_id"),
            status: get_opt("status").unwrap_or_else(|| "ok".into()),
            assurance: get_opt("assurance"),
            identity_revision: get_u64("identity_revision"),
            fleet_revision: get_u64("fleet_revision"),
            artifact_name: get_opt("artifact_name"),
            mime_type: get_opt("mime_type"),
            artifact_json: artifact_json.unwrap_or_else(|| "{}".into()),
            hops_json,
            created_at: get_u64("created_at").unwrap_or(0),
        }))
    }

    /// Fetch all step results stored under `coop:run:{fleet}:{tenant}:{workflow_id}:steps`.
    pub async fn get_run_steps(
        &self,
        fleet_id: &str,
        tenant_id: &str,
        workflow_id: &str,
    ) -> Result<Vec<StoredResult>> {
        let mut conn = self.manager();
        let raw: HashMap<String, String> = conn
            .hgetall(keys::run_folder_steps(fleet_id, tenant_id, workflow_id))
            .await
            .context("get run steps")?;
        let mut steps = Vec::with_capacity(raw.len());
        for value in raw.into_values() {
            steps.push(serde_json::from_str(&value).context("parse run step json")?);
        }
        steps.sort_by_key(|s: &StoredResult| s.created_at);
        Ok(steps)
    }

    // ── Runs ───────────────────────────────────────────────────────────

    pub async fn put_run(&self, run: &StoredRun) -> Result<()> {
        let mut conn = self.manager();
        let key = keys::run(&run.workflow_id);
        let json = serde_json::to_string(run)?;
        let _: () = conn.set(&key, json).await.context("put run")?;
        Ok(())
    }

    pub async fn get_run(&self, workflow_id: &str) -> Result<Option<StoredRun>> {
        let mut conn = self.manager();
        let raw: Option<String> = conn.get(keys::run(workflow_id)).await.context("get run")?;
        raw.map(|s| serde_json::from_str(&s).context("parse run json"))
            .transpose()
    }
}
