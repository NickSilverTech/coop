# `coop-temporal`

Temporal worker and durable workflow crate (Process BC) — owns `ContractPipeline`, `TenantOnboarding`, and `PrePilotAnalysis`, communicating with Coop solely through the `CoopGateway` port.

## Architecture (Clean Architecture + SOLID)

```
┌──────────────────────────────────────────────────────────┐
│ Binaries (src/bin/)                                      │
│  • worker.rs   Registers workflows & CoopActivities      │
│  • start.rs    CLI starter for workflow runs             │
│  • signal.rs   CLI sender for GateDecision / AnswerBatch │
└───────────────────────────┬──────────────────────────────┘
                            │
                            ▼
┌──────────────────────────────────────────────────────────┐
│ Workflows (src/workflows/)                               │
│  • mod.rs       ContractPipeline + run_draft_hops()      │
│  • onboard.rs   TenantOnboarding                         │
│  • prepilot.rs  PrePilotAnalysis                         │
└───────────────────────────┬──────────────────────────────┘
                            │
                            ▼
┌──────────────────────────────────────────────────────────┐
│ Domain & Errors (src/domain.rs, src/error.rs)            │
│  • domain.rs   Fleet, GateCommand, GateStrategy, inputs  │
│  • error.rs    Unified Error + retryable/non-retryable   │
└───────────────────────────┬──────────────────────────────┘
                            │
                            ▼
┌──────────────────────────────────────────────────────────┐
│ Infrastructure (src/activities.rs, adapters.rs, lib.rs)  │
│  • activities.rs  CoopActivities (Temporal Mediator)     │
│  • adapters.rs    CoopGateway port + CoopHttpAdapter     │
│  • lib.rs         connect(), env_flag(), public exports  │
└──────────────────────────────────────────────────────────┘
```

## Design Patterns Used
- **Port & Adapter:** `CoopGateway` trait and `CoopHttpAdapter` live together in `adapters.rs`.
- **Mediator:** `CoopActivities` bridges Temporal workflow execution to `CoopGateway` calls.
- **Template Method / Saga:** `workflows/mod.rs` (`run_draft_hops`) invokes `contract.request` → `contract.draft` → `contract.dpa`, then waits at `human.review_drafts`.
- **Strategy:** `GateCommand::strategy()` maps human gate decisions to `GateStrategy` transitions.
- **Recipe Re-exports:** Shared hop recipes are re-exported directly from `coop-recipes` in `lib.rs`.
