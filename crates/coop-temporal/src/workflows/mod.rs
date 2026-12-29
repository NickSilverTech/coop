//! Temporal process manager — executes ContractPipeline **Saga** skeleton.
//! Decisions live here and in `domain` (Strategy / Command).

pub mod onboard;
pub mod prepilot;

use std::time::Duration;

use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{
    ActivityOptions, SyncWorkflowContext, WorkflowContext, WorkflowContextView, WorkflowResult,
};

use crate::activities::CoopActivities;
use crate::domain::{
    ContractPipelineInput, ContractPipelineResult, Fleet, GateCommand, GateStrategy, Hop,
    PipelineStatus, RunSequenceArgs, SequenceStageResult, CONTRACT_PIPELINE_DRAFT, GATE_TIMEOUT,
    REVIEW_DRAFTS,
};

async fn run_stage(
    ctx: &mut WorkflowContext<ContractPipeline>,
    input: &ContractPipelineInput,
    on: &str,
    data: &serde_json::Value,
    attempt: u32,
    review_comment: Option<String>,
    opts: &ActivityOptions,
) -> Result<SequenceStageResult, temporalio_sdk::ActivityExecutionError> {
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

/// Shared activity options (timeouts). Non-retryable kinds are set in [`crate::error::Error`].
pub fn activity_opts() -> ActivityOptions {
    ActivityOptions::with_start_to_close_timeout(Duration::from_secs(180))
        .heartbeat_timeout(Duration::from_secs(30))
        .build()
}

/// Onboard seed can take minutes (Neo4j graph + pilot users).
pub fn provision_activity_opts() -> ActivityOptions {
    ActivityOptions::with_start_to_close_timeout(Duration::from_secs(300))
        .heartbeat_timeout(Duration::from_secs(60))
        .build()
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
        let fleet = ctx
            .execute_activity(
                CoopActivities::load_fleet,
                input.fleet_id.clone(),
                opts.clone(),
            )
            .await?;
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
            let timed_out = temporalio_sdk::workflows::select! {
                _ = ctx.timer(GATE_TIMEOUT) => true,
                _ = ctx.wait_condition(|s| s.gate.is_some()) => false,
            };
            if timed_out {
                ctx.state_mut(|s| s.pending_gate = None);
                return Ok(input.result(PipelineStatus::TimedOut, hops, None, None));
            }
            let Some(gate) = ctx.state_mut(|s| s.gate.take()) else {
                continue;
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
