//! Temporal process manager — executes ContractPipeline **Saga** skeleton.
//! Decisions live here and in `domain` (Strategy / Command).

pub mod onboard;
pub mod prepilot;

use std::time::Duration;

use serde_json::Value;
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{
    ActivityExecutionError, ActivityOptions, SyncWorkflowContext, WorkflowContext,
    WorkflowContextView, WorkflowResult,
};

use crate::activities::CoopActivities;
use crate::domain::{
    ContractPipelineInput, ContractPipelineResult, Fleet, GateCommand, GateDecisionKind,
    GateStrategy, Hop, InvokeSkillArgs, PipelineStatus, RunSequenceArgs, SequenceStageResult,
    CONTRACT_PIPELINE_DRAFT, GATE_TIMEOUT, REVIEW_DRAFTS,
};

const AGENTS_HTTP_TARGET: &str = "agents-http";

fn activity_opts_with(start_to_close_secs: u64, heartbeat_secs: u64) -> ActivityOptions {
    ActivityOptions::with_start_to_close_timeout(Duration::from_secs(start_to_close_secs))
        .heartbeat_timeout(Duration::from_secs(heartbeat_secs))
        .build()
}

/// Shared activity options (timeouts). Non-retryable kinds are set in [`crate::error::Error`].
pub fn activity_opts() -> ActivityOptions {
    activity_opts_with(180, 30)
}

/// Onboard seed can take minutes (Neo4j graph + pilot users).
pub fn provision_activity_opts() -> ActivityOptions {
    activity_opts_with(300, 60)
}

#[allow(clippy::result_large_err)]
pub(super) async fn load_fleet<W>(
    ctx: &mut WorkflowContext<W>,
    fleet_id: &str,
    opts: &ActivityOptions,
) -> Result<Fleet, ActivityExecutionError> {
    ctx.execute_activity(
        CoopActivities::load_fleet,
        fleet_id.to_owned(),
        opts.clone(),
    )
    .await
}

#[allow(clippy::result_large_err)]
pub(super) async fn invoke_skill<W>(
    ctx: &mut WorkflowContext<W>,
    skill: &str,
    data: Value,
    opts: ActivityOptions,
) -> Result<Value, ActivityExecutionError> {
    ctx.execute_activity(
        CoopActivities::invoke_skill,
        InvokeSkillArgs {
            skill: skill.to_owned(),
            target_agent: AGENTS_HTTP_TARGET.to_owned(),
            data,
        },
        opts,
    )
    .await
}

/// Wait for a signal predicate or return `None` on timeout.
/// Preserves the exact `timer` + `wait_condition` command order for replay safety.
pub(super) async fn await_signal<W, T>(
    ctx: &mut WorkflowContext<W>,
    timeout: Duration,
    has_signal: impl Fn(&W) -> bool,
    take_signal: impl FnOnce(&mut W) -> Option<T>,
) -> Option<T> {
    let timed_out = temporalio_sdk::workflows::select! {
        _ = ctx.timer(timeout) => true,
        _ = ctx.wait_condition(has_signal) => false,
    };
    if timed_out {
        None
    } else {
        ctx.state_mut(take_signal)
    }
}

/// Wait for an authorized `Approve` / `Reject` gate signal (ignoring `Changes` and unauthorized actors).
/// Clears `pending_gate` before returning. Preserves exact timer + wait_condition order for replay safety.
pub(super) async fn await_authorized_gate<W>(
    ctx: &mut WorkflowContext<W>,
    fleet: &Fleet,
    timeout: Duration,
    has_gate: impl Fn(&W) -> bool,
    take_gate: impl Fn(&mut W) -> Option<GateCommand>,
    clear_pending: impl FnOnce(&mut W),
) -> (PipelineStatus, Option<GateCommand>) {
    loop {
        let Some(gate) = await_signal(ctx, timeout, &has_gate, &take_gate).await else {
            ctx.state_mut(clear_pending);
            return (PipelineStatus::TimedOut, None);
        };
        let gate = gate.normalize();
        if !fleet.allows_member(&gate.actor) {
            continue;
        }
        let status = match gate.decision {
            GateDecisionKind::Approve => PipelineStatus::Completed,
            GateDecisionKind::Reject => PipelineStatus::Rejected,
            GateDecisionKind::Changes => continue,
        };
        ctx.state_mut(clear_pending);
        return (status, Some(gate));
    }
}

#[allow(clippy::result_large_err)]
async fn run_stage(
    ctx: &mut WorkflowContext<ContractPipeline>,
    input: &ContractPipelineInput,
    on: &str,
    data: &Value,
    attempt: u32,
    review_comment: Option<String>,
    opts: &ActivityOptions,
) -> Result<SequenceStageResult, ActivityExecutionError> {
    ctx.execute_activity(
        CoopActivities::run_sequence_stage,
        RunSequenceArgs {
            on: on.into(),
            data: data.clone(),
            dry_run: false,
            review_comment,
            idempotency_key: Some(input.stage_idempotency_key(on, attempt)),
        },
        opts.clone(),
    )
    .await
}

#[workflow]
pub struct ContractPipeline {
    input: ContractPipelineInput,
    fleet: Option<Fleet>,
    /// Gate currently awaited — signals for other gate ids are ignored.
    pending_gate: Option<String>,
    gate: Option<GateCommand>,
}

#[workflow_methods]
impl ContractPipeline {
    #[init]
    fn new(_ctx: &WorkflowContextView, input: ContractPipelineInput) -> Self {
        Self {
            input,
            fleet: None,
            pending_gate: None,
            gate: None,
        }
    }

    #[run]
    pub async fn run(ctx: &mut WorkflowContext<Self>) -> WorkflowResult<ContractPipelineResult> {
        let input = ctx.state(|s| s.input.clone());
        let opts = activity_opts();
        let on = CONTRACT_PIPELINE_DRAFT;

        // 1. Fleet aggregate
        let fleet = load_fleet(ctx, &input.fleet_id, &opts).await?;
        ctx.state_mut(|s| s.fleet = Some(fleet.clone()));

        let mut hops: Vec<Hop> = Vec::new();
        let data = input.stage_data();
        let mut stage_attempt: u32 = 0;

        // 2. Draft stage hops (Coop template)
        let stage = run_stage(ctx, &input, on, &data, stage_attempt, None, &opts).await?;
        hops.extend(stage.hops);
        if !stage.ok {
            return Ok(input.result(PipelineStatus::Rejected, hops, None, None));
        }
        let mut stage_next = stage.next;

        // 3–4. Await Gate Command → Strategy (one redo allowed).
        ctx.state_mut(|s| s.pending_gate = Some(REVIEW_DRAFTS.into()));
        let mut changes_used = false;
        loop {
            let Some(gate) =
                await_signal(ctx, GATE_TIMEOUT, |s| s.gate.is_some(), |s| s.gate.take()).await
            else {
                ctx.state_mut(|s| s.pending_gate = None);
                return Ok(input.result(PipelineStatus::TimedOut, hops, None, None));
            };

            match gate.strategy(&fleet, stage_next.clone()) {
                GateStrategy::Complete { next } => {
                    ctx.state_mut(|s| s.pending_gate = None);
                    return Ok(input.result(PipelineStatus::Completed, hops, Some(gate), next));
                }
                GateStrategy::Reject | GateStrategy::Unauthorized => {
                    ctx.state_mut(|s| s.pending_gate = None);
                    return Ok(input.result(PipelineStatus::Rejected, hops, Some(gate), None));
                }
                GateStrategy::RedoDraft { comment } if !changes_used => {
                    changes_used = true;
                    stage_attempt += 1;
                    let redo =
                        run_stage(ctx, &input, on, &data, stage_attempt, Some(comment), &opts)
                            .await?;
                    hops.extend(redo.hops);
                    if !redo.ok {
                        ctx.state_mut(|s| s.pending_gate = None);
                        return Ok(input.result(PipelineStatus::Rejected, hops, None, None));
                    }
                    stage_next = redo.next.or(stage_next);
                }
                GateStrategy::RedoDraft { .. } => {
                    // Second changes → reject (v1)
                    ctx.state_mut(|s| s.pending_gate = None);
                    return Ok(input.result(PipelineStatus::Rejected, hops, Some(gate), None));
                }
            }
        }
    }

    #[signal(name = "GateDecision")]
    pub fn gate_decision(&mut self, _ctx: &mut SyncWorkflowContext<Self>, cmd: GateCommand) {
        let cmd = cmd.normalize();
        if self.pending_gate.as_deref() == Some(cmd.gate_id.as_str()) {
            self.gate = Some(cmd);
        }
    }
}
