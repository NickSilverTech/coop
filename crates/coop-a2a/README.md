# `coop-a2a`

Coop A2A auth hub and HTTP gateway — routes `message/send` across registered agent adapters with Identity AuthN/AuthZ, fail-closed fleet isolation, and optional Temporal workflow orchestration.

## Architecture (Clean Architecture + Bounded Contexts)

```
┌──────────────────────────────────────────────────────────────────────┐
│ Presentation (http/ & bin/gateway.rs)                                │
│  • http/mod.rs       AppState, json_error, require_store, scope gate │
│  • http/routing.rs   POST /a2a (JSON-RPC message/send)               │
│  • http/identity.rs  /whoami, /identity/principals*                  │
│  • http/registry/    /.well-known/agent.json, /fleets*, /agents/connect│
│  • http/runs.rs      /fleets/{id}/runs* (Temporal HTTP facade)       │
│  • http/health.rs    /health, /ready                                 │
└───────────────────────────────────┬──────────────────────────────────┘
                                    │
                                    ▼
┌──────────────────────────────────────────────────────────────────────┐
│ Application / Use Cases                                              │
│  • hub/mod.rs        HubService (AuthN -> AuthZ -> dispatch/fallback)│
│  • hub/membership.rs Fleet policy adapter (delegates to coop-domain) │
│  • hub/results.rs    Result persistence (coop:result:*) & coop_trust │
│  • connect.rs        Runtime upstream registration (prepare/commit)  │
└───────────────────────────────────┬──────────────────────────────────┘
                                    │
                                    ▼
┌──────────────────────────────────────────────────────────────────────┐
│ Domain Ports & Contracts                                             │
│  • agent_backend.rs  AgentBackend trait, AgentRegistry, build_backend│
│  • card.rs           AgentCard, McpBinding, build_card               │
│  • models.rs         JsonRpcRequest/Response, A2A DTOs, audit_decision│
└───────────────────────────────────┬──────────────────────────────────┘
                                    │
                                    ▼
┌──────────────────────────────────────────────────────────────────────┐
│ Infrastructure Adapters & Observability                              │
│  • adapters/lindle.rs  AgentsHttpClient                              │
│  • adapters/mas.rs     MasHttpClient                                 │
│  • adapters/mcp.rs     McpClient (JSON-RPC + tools/list discovery)   │
│  • adapters/peer.rs    A2aPeerClient                                 │
│  • adapters/http_base.rs / client.rs  Shared HTTP & A2A transport    │
│  • observability.rs    Langfuse OTEL tracing & secret redaction      │
└──────────────────────────────────────────────────────────────────────┘
```

## Bounded Context Ownership

| Context | Owned by `coop-a2a` | Delegated to |
| --- | --- | --- |
| **Identity** | HTTP AuthN/AuthZ gate + provisioning endpoints | `coop-identity` + `coop-domain` + `coop-store` |
| **Registry** | Runtime `AgentRegistry` + `POST /agents/connect` + `/fleets*` | `coop-registry` + `coop-store` |
| **Routing** | `HubService` single-hop skill dispatch, fallback, `coop_trust` | Target `AgentBackend` adapters |
| **Process** | Temporal HTTP facade (`/fleets/{id}/runs*`) | `coop-temporal` |
