//! Temporal client operations for Coop fleets (start / signal / describe).

use crate::{
    connect, AnswerBatch, ContractPipeline, ContractPipelineInput, DraftPackage, GateCommand,
    GateDecisionKind, PrePilotAnalysis, PrePilotAnalysisInput, TenantOnboarding,
    TenantOnboardingInput, TASK_QUEUE,
};
use serde::Deserialize;
use serde_json::{json, Value};
use temporalio_client::{WorkflowDescribeOptions, WorkflowSignalOptions, WorkflowStartOptions};

#[derive(Clone)]
pub struct TemporalConfig {
    pub temporal_address: String,
    pub temporal_namespace: String,
    pub task_queue: String,
}

impl TemporalConfig {
    pub fn from_env() -> Self {
        Self {
            temporal_address: std::env::var("TEMPORAL_ADDRESS")
                .unwrap_or_else(|_| "localhost:7233".into()),
            temporal_namespace: std::env::var("TEMPORAL_NAMESPACE")
                .unwrap_or_else(|_| "default".into()),
            task_queue: std::env::var("TEMPORAL_TASK_QUEUE").unwrap_or_else(|_| TASK_QUEUE.into()),
        }
    }

    /// Open a Temporal frontend connection to verify readiness.
    pub async fn ping(&self) -> anyhow::Result<()> {
        let _ = connect().await?;
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
pub struct FleetStartBody {
    /// `PrePilotAnalysis` | `TenantOnboarding` | `ContractPipeline`
    pub workflow: String,
    #[serde(default)]
    pub run_key: Option<String>,
    pub company: String,
    #[serde(default)]
    pub tenant_id: Option<String>,
    #[serde(default)]
    pub seed_tier: Option<String>,
    #[serde(default)]
    pub answer_pack: Option<Value>,
    #[serde(default)]
    pub question_sets: Option<Vec<String>>,
    #[serde(default)]
    pub auto_approve: Option<bool>,
    #[serde(default)]
    pub data: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct FleetSignalBody {
    /// `GateDecision` | `AnswerBatch`
    pub signal: String,
    #[serde(default)]
    pub gate_id: Option<String>,
    #[serde(default = "default_actor")]
    pub actor: String,
    #[serde(default = "default_approve")]
    pub decision: String,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub answers: Option<Value>,
    #[serde(default)]
    pub workflow: Option<String>,
}

fn default_actor() -> String {
    "operator".into()
}
fn default_approve() -> String {
    "approve".into()
}

pub enum FleetRunError {
    BadRequest(Value),
    Upstream(String),
}

#[derive(Clone, Copy)]
enum WorkflowKind {
    PrePilotAnalysis,
    TenantOnboarding,
    ContractPipeline,
}

impl WorkflowKind {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "prepilotanalysis" | "prepilot" | "prepilot.analysis" => Some(Self::PrePilotAnalysis),
            "tenantonboarding" | "onboard" | "onboarding" => Some(Self::TenantOnboarding),
            "contractpipeline" | "contract" => Some(Self::ContractPipeline),
            _ => None,
        }
    }

    fn from_workflow_id(workflow_id: &str, explicit: Option<&str>) -> anyhow::Result<Self> {
        if let Some(w) = explicit {
            return Self::parse(w).ok_or_else(|| anyhow::anyhow!("unknown workflow `{w}`"));
        }
        Ok(if workflow_id.contains(":onboard:") {
            Self::TenantOnboarding
        } else if workflow_id.contains(":prepilot:") {
            Self::PrePilotAnalysis
        } else {
            Self::ContractPipeline
        })
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::PrePilotAnalysis => "PrePilotAnalysis",
            Self::TenantOnboarding => "TenantOnboarding",
            Self::ContractPipeline => "ContractPipeline",
        }
    }

    fn default_gate_id(self) -> &'static str {
        match self {
            Self::PrePilotAnalysis => "prepilot.review",
            Self::TenantOnboarding => "onboard.review_tenant",
            Self::ContractPipeline => "human.review_drafts",
        }
    }
}

fn run_key_or_now(prefix: &str, run_key: Option<String>) -> String {
    run_key.unwrap_or_else(|| {
        format!(
            "{prefix}:{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        )
    })
}

fn parse_decision(raw: &str) -> anyhow::Result<GateDecisionKind> {
    match raw.to_ascii_lowercase().as_str() {
        "approve" => Ok(GateDecisionKind::Approve),
        "reject" => Ok(GateDecisionKind::Reject),
        "changes" => Ok(GateDecisionKind::Changes),
        other => anyhow::bail!("decision must be approve|reject|changes, got {other}"),
    }
}

pub async fn start_fleet_run(
    cfg: &TemporalConfig,
    fleet_id: &str,
    body: FleetStartBody,
    security: Value,
) -> Result<String, FleetRunError> {
    let client = connect()
        .await
        .map_err(|e| FleetRunError::Upstream(format!("temporal connect: {e}")))?;
    let Some(kind) = WorkflowKind::parse(&body.workflow) else {
        return Err(FleetRunError::BadRequest(json!({
            "error": format!("unknown workflow `{}`", body.workflow),
            "allowed": ["PrePilotAnalysis", "TenantOnboarding", "ContractPipeline"],
        })));
    };
    let result = match kind {
        WorkflowKind::PrePilotAnalysis => {
            let input = PrePilotAnalysisInput {
                fleet_id: fleet_id.to_string(),
                run_key: run_key_or_now("prepilot", body.run_key),
                company: body.company,
                tenant_id: body.tenant_id,
                seed_tier: body.seed_tier.unwrap_or_else(|| "standard".into()),
                question_sets: body.question_sets.unwrap_or_default(),
                answer_pack: body.answer_pack.unwrap_or(Value::Null),
                auto_approve: body.auto_approve.unwrap_or(false),
                coop_security: Some(security),
            };
            let id = input.workflow_id();
            client
                .start_workflow(
                    PrePilotAnalysis::run,
                    input,
                    WorkflowStartOptions::new(&cfg.task_queue, &id).build(),
                )
                .await
                .map(|_| id)
        }
        WorkflowKind::TenantOnboarding => {
            let input = TenantOnboardingInput {
                fleet_id: fleet_id.to_string(),
                run_key: run_key_or_now("onboard", body.run_key),
                company: body.company,
                tenant_id: body.tenant_id,
                seed_tier: body.seed_tier.unwrap_or_else(|| "lite".into()),
                answer_pack: body.answer_pack.unwrap_or_else(|| json!({})),
                auto_approve: body.auto_approve.unwrap_or(false),
                coop_security: Some(security),
            };
            let id = input.workflow_id();
            client
                .start_workflow(
                    TenantOnboarding::run,
                    input,
                    WorkflowStartOptions::new(&cfg.task_queue, &id).build(),
                )
                .await
                .map(|_| id)
        }
        WorkflowKind::ContractPipeline => {
            let run_key = run_key_or_now("ctr", body.run_key);
            let input = ContractPipelineInput {
                fleet_id: fleet_id.to_string(),
                run_key: run_key.clone(),
                company: body.company.clone(),
                contract_id: Some(run_key),
                tenant_id: body.tenant_id,
                package: DraftPackage::for_company(&body.company),
                data: body.data.unwrap_or_else(|| json!({})),
                coop_security: Some(security),
            };
            let id = input.workflow_id();
            client
                .start_workflow(
                    ContractPipeline::run,
                    input,
                    WorkflowStartOptions::new(&cfg.task_queue, &id).build(),
                )
                .await
                .map(|_| id)
        }
    };
    result.map_err(|e| FleetRunError::Upstream(format!("start failed: {e}")))
}

pub async fn signal_fleet_run(workflow_id: &str, body: FleetSignalBody) -> anyhow::Result<Value> {
    let client = connect()
        .await
        .map_err(|e| anyhow::anyhow!("temporal connect: {e}"))?;
    let kind = WorkflowKind::from_workflow_id(workflow_id, body.workflow.as_deref())?;
    let signal = body.signal.to_ascii_lowercase();
    let opts = WorkflowSignalOptions::default();

    match (kind, signal.as_str()) {
        (WorkflowKind::PrePilotAnalysis, "answerbatch" | "answer_batch" | "answers") => {
            let payload = AnswerBatch {
                gate_id: body
                    .gate_id
                    .unwrap_or_else(|| "prepilot.collect.report".into()),
                actor: body.actor,
                answers: body.answers.unwrap_or_else(|| json!({})),
            };
            client
                .get_workflow_handle::<PrePilotAnalysis>(workflow_id)
                .signal(PrePilotAnalysis::answer_batch, payload.clone(), opts)
                .await?;
            Ok(json!({ "signaled": true, "signal": "AnswerBatch", "payload": payload }))
        }
        (kind, "gatedecision" | "gate_decision" | "gate") => {
            let payload = GateCommand {
                gate_id: body
                    .gate_id
                    .unwrap_or_else(|| kind.default_gate_id().into()),
                decision: parse_decision(&body.decision)?,
                actor: body.actor,
                comment: body.comment,
            };
            match kind {
                WorkflowKind::PrePilotAnalysis => {
                    client
                        .get_workflow_handle::<PrePilotAnalysis>(workflow_id)
                        .signal(PrePilotAnalysis::gate_decision, payload.clone(), opts)
                        .await?;
                }
                WorkflowKind::TenantOnboarding => {
                    client
                        .get_workflow_handle::<TenantOnboarding>(workflow_id)
                        .signal(TenantOnboarding::gate_decision, payload.clone(), opts)
                        .await?;
                }
                WorkflowKind::ContractPipeline => {
                    client
                        .get_workflow_handle::<ContractPipeline>(workflow_id)
                        .signal(ContractPipeline::gate_decision, payload.clone(), opts)
                        .await?;
                }
            }
            Ok(json!({ "signaled": true, "signal": "GateDecision", "payload": payload }))
        }
        (w, sig) => anyhow::bail!("unsupported signal `{sig}` for workflow `{}`", w.as_str()),
    }
}

pub async fn describe_fleet_run(workflow_id: &str) -> anyhow::Result<Value> {
    let client = connect()
        .await
        .map_err(|e| anyhow::anyhow!("temporal connect: {e}"))?;
    let kind =
        WorkflowKind::from_workflow_id(workflow_id, None).unwrap_or(WorkflowKind::ContractPipeline);
    let opts = WorkflowDescribeOptions::default();
    let desc = match kind {
        WorkflowKind::PrePilotAnalysis => {
            client
                .get_workflow_handle::<PrePilotAnalysis>(workflow_id)
                .describe(opts)
                .await?
        }
        WorkflowKind::TenantOnboarding => {
            client
                .get_workflow_handle::<TenantOnboarding>(workflow_id)
                .describe(opts)
                .await?
        }
        WorkflowKind::ContractPipeline => {
            client
                .get_workflow_handle::<ContractPipeline>(workflow_id)
                .describe(opts)
                .await?
        }
    };
    Ok(json!({
        "workflowId": workflow_id,
        "workflow": kind.as_str(),
        "status": format!("{:?}", desc.status()),
        "runId": desc.run_id(),
    }))
}
