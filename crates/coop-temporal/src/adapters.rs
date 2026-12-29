//! Outbound port & HTTP adapter for Coop (`/fleets`, `/a2a`).

use reqwest::{Client, RequestBuilder};
use serde_json::{json, Value};
use std::future::Future;
use std::time::Duration;

use crate::domain::{Fleet, InvokeSkillArgs, RunSequenceArgs, SequenceStageResult};
use crate::error::{Error, Result};

/// Port — workflows/activities depend on this interface, not on HTTP details.
pub trait CoopGateway: Send + Sync {
    fn base_url(&self) -> &str;
    fn dry_run(&self) -> bool;

    fn load_fleet(&self, fleet_id: &str) -> impl Future<Output = Result<Fleet>> + Send;

    fn run_sequence(
        &self,
        args: RunSequenceArgs,
    ) -> impl Future<Output = Result<SequenceStageResult>> + Send;

    fn invoke_skill(&self, args: InvokeSkillArgs) -> impl Future<Output = Result<Value>> + Send;
}

#[derive(Clone)]
pub struct CoopHttpAdapter {
    http: Client,
    base_url: String,
    api_key: String,
    dry_run: bool,
}

impl CoopHttpAdapter {
    pub fn from_env() -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            base_url: std::env::var("COOP_BASE_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:7090".into())
                .trim_end_matches('/')
                .into(),
            api_key: std::env::var("COOP_API_KEY").unwrap_or_else(|_| "gateway-service-key".into()),
            dry_run: crate::env_flag("COOP_DRY_RUN"),
        }
    }

    fn authed(&self, req: RequestBuilder) -> RequestBuilder {
        req.header("Authorization", format!("Bearer {}", self.api_key))
    }

    async fn a2a_send(&self, skill: &str, target_agent: &str, data: Value) -> Result<Value> {
        let res: Value = self
            .authed(self.http.post(format!("{}/a2a", self.base_url)))
            .json(&json!({
                "jsonrpc": "2.0",
                "id": uuid::Uuid::new_v4().to_string(),
                "method": "message/send",
                "params": {
                    "skill": skill,
                    "target_agent": target_agent,
                    "message": {
                        "role": "user",
                        "parts": [{ "kind": "data", "data": data }]
                    }
                }
            }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        if let Some(err) = res.get("error") {
            let msg = err
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("a2a error");
            return Err(Error::a2a(skill, msg));
        }
        Ok(res.get("result").cloned().unwrap_or(Value::Null))
    }
}

impl CoopGateway for CoopHttpAdapter {
    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn dry_run(&self) -> bool {
        self.dry_run
    }

    async fn load_fleet(&self, fleet_id: &str) -> Result<Fleet> {
        let res = self
            .authed(
                self.http
                    .get(format!("{}/fleets/{fleet_id}", self.base_url)),
            )
            .send()
            .await?
            .error_for_status()?;
        Fleet::from_json(fleet_id, &res.json().await?)
    }

    async fn run_sequence(&self, args: RunSequenceArgs) -> Result<SequenceStageResult> {
        let dry_run = args.dry_run || self.dry_run;
        let mut data = args.data;
        if let (Some(comment), Some(obj)) = (&args.review_comment, data.as_object_mut()) {
            obj.insert("reviewComment".into(), json!(comment));
        }
        if let Some(key) = &args.idempotency_key {
            if let Some(obj) = data.as_object_mut() {
                obj.insert("idempotencyKey".into(), json!(key));
            }
        }
        let body = json!({ "on": args.on, "dry_run": dry_run, "data": data });
        let task = self
            .a2a_send("procurement.sequence", "procurement-orchestrator", body)
            .await?;
        let stage = SequenceStageResult::from_task(&task, dry_run);
        if !stage.ok {
            let failed: Vec<_> = stage
                .hops
                .iter()
                .filter(|h| h.status.is_error())
                .map(|h| format!("{}:{}", h.skill, h.hop_id))
                .collect();
            return Err(Error::hop(failed.join(", ")));
        }
        Ok(stage)
    }

    async fn invoke_skill(&self, args: InvokeSkillArgs) -> Result<Value> {
        if self.dry_run {
            return Ok(json!({
                "status": "ok",
                "dryRun": true,
                "skill": args.skill,
                "tenantId": args.data.get("tenantId").cloned().unwrap_or(json!("acme")),
                "seedTier": args.data.get("seedTier").cloned().unwrap_or(json!("standard")),
                "seedSummary": { "dryRun": true }
            }));
        }
        let task = self
            .a2a_send(&args.skill, &args.target_agent, args.data)
            .await?;
        // Prefer nested data / artifact; else whole result.
        if let Some(data) = task.pointer("/status/message/parts/0/data").cloned() {
            return Ok(data);
        }
        if let Some(data) = task
            .pointer("/artifact/data")
            .or_else(|| task.pointer("/artifacts/0/data"))
            .cloned()
        {
            return Ok(data);
        }
        if let Some(data) = task.get("data").cloned() {
            return Ok(data);
        }
        Ok(task)
    }
}
