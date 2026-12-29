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
│ Workflows & Saga (src/workflows/, src/saga.rs)           │
│  • workflows/mod.rs       ContractPipeline + run_stage() │
│  • workflows/onboard.rs   TenantOnboarding               │
│  • workflows/prepilot.rs  PrePilotAnalysis               │
│  • saga.rs                Pure stage/gate transitions    │
└───────────────────────────┬──────────────────────────────┘
                            │
                            ▼
┌──────────────────────────────────────────────────────────┐
│ Domain & Ports (src/domain.rs, src/ports.rs, src/error.rs)
│  • domain.rs   Fleet, GateCommand, GateStrategy, inputs  │
│  • ports.rs    CoopGateway trait (transport-agnostic)    │
│  • error.rs    Unified Error + retryable/non-retryable   │
└───────────────────────────┬──────────────────────────────┘
                            │
                            ▼
┌──────────────────────────────────────────────────────────┐
│ Infrastructure (src/activities.rs, adapters.rs, connect.rs)
│  • activities.rs  CoopActivities (Temporal Mediator)     │
│  • adapters.rs    CoopHttpAdapter (30s timeout, authed)  │
│  • connect.rs     Temporal SDK envconfig client          │
└──────────────────────────────────────────────────────────┘
```

## Design Patterns Used
- **Port & Adapter:** `CoopGateway` trait (`ports.rs`) implemented by `CoopHttpAdapter` (`adapters.rs`).
- **Mediator:** `CoopActivities` bridges Temporal workflow execution to `CoopGateway` calls.
- **Template Method / Saga:** `workflows/mod.rs` (`run_stage`) + `saga.rs` fix the draft → gate → complete/reject/redo skeleton.
- **Strategy:** `GateCommand::strategy()` maps human gate decisions to `GateStrategy` transitions.
- **Recipe Re-exports:** Shared hop recipes are re-exported directly from `coop-recipes` in `lib.rs`.
