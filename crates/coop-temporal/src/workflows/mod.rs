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
    command_hops, hop_status_from_artifact, ContractPipelineInput, ContractPipelineResult, Fleet,
    GateCommand, GateDecisionKind, GateStrategy, Hop, InvokeSkillArgs, PipelineStatus,
    CONTRACT_PIPELINE_DRAFT, GATE_TIMEOUT, REVIEW_DRAFTS,
};

const AGENTS_HTTP_TARGET: &str = "agents-http";

fn activity_opts_with(start_to_close_secs: u64) -> ActivityOptions {
    ActivityOptions::with_start_to_close_timeout(Duration::from_secs(start_to_close_secs)).build()
}

/// Shared activity options (timeouts). Non-retryable kinds are set in [`crate::error::Error`].
/// No `heartbeat_timeout`: single-HTTP-call activities do not send heartbeats.
pub fn activity_opts() -> ActivityOptions {
    activity_opts_with(180)
}

/// Onboard seed can take minutes (Neo4j graph + pilot users).
pub fn provision_activity_opts() -> ActivityOptions {
    activity_opts_with(300)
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
    invoke_skill_on(ctx, AGENTS_HTTP_TARGET, skill, data, opts).await
}

#[allow(clippy::result_large_err)]
pub(super) async fn invoke_skill_on<W>(
    ctx: &mut WorkflowContext<W>,
    target_agent: &str,
    skill: &str,
    data: Value,
    opts: ActivityOptions,
) -> Result<Value, ActivityExecutionError> {
    ctx.execute_activity(
        CoopActivities::invoke_skill,
        InvokeSkillArgs {
            skill: skill.to_owned(),
            target_agent: target_agent.to_owned(),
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
async fn run_draft_hops(
    ctx: &mut WorkflowContext<ContractPipeline>,
    input: &ContractPipelineInput,
    attempt: u32,
    review_comment: Option<String>,
    opts: &ActivityOptions,
) -> Result<Vec<Hop>, ActivityExecutionError> {
    let mut hops = Vec::new();
    for spec in command_hops(CONTRACT_PIPELINE_DRAFT) {
        let artifact = invoke_skill_on(
            ctx,
            &spec.target_agent,
            &spec.skill,
            input.hop_data(attempt, &spec.id, review_comment.as_deref()),
            opts.clone(),
        )
        .await?;
        hops.push(Hop {
            hop_id: spec.id,
            skill: spec.skill,
            target_agent: spec.target_agent,
            status: hop_status_from_artifact(&artifact),
            artifact,
        });
    }
    Ok(hops)
}

fn hops_ok(hops: &[Hop]) -> bool {
    hops.iter().all(|hop| !hop.status.is_error())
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

        // 1. Fleet aggregate
        let fleet = load_fleet(ctx, &input.fleet_id, &opts).await?;
        ctx.state_mut(|s| s.fleet = Some(fleet.clone()));

        let mut hops: Vec<Hop> = Vec::new();
        let mut stage_attempt: u32 = 0;

        // 2. Draft stage hops: contract.request → contract.draft → contract.dpa
        hops.extend(run_draft_hops(ctx, &input, stage_attempt, None, &opts).await?);
        if hops.is_empty() || !hops_ok(&hops) {
            return Ok(input.result(PipelineStatus::Rejected, hops, None, None));
        }
        let mut stage_next = coop_recipes::next_event(CONTRACT_PIPELINE_DRAFT);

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
                        run_draft_hops(ctx, &input, stage_attempt, Some(comment), &opts).await?;
                    let redo_ok = !redo.is_empty() && hops_ok(&redo);
                    hops.extend(redo);
                    if !redo_ok {
                        ctx.state_mut(|s| s.pending_gate = None);
                        return Ok(input.result(PipelineStatus::Rejected, hops, None, None));
                    }
                    stage_next = coop_recipes::next_event(CONTRACT_PIPELINE_DRAFT).or(stage_next);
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
