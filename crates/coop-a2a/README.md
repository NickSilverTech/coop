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
| **Identity** | HTTP AuthN/AuthZ gate + provisioning endpoints | `coop-identity` (`IdentityError`) + `coop-domain` + `coop-store` |
| **Registry** | Runtime `AgentRegistry` + `POST /agents/connect` + `/fleets*` | `coop-registry` + `coop-store` |
| **Routing** | `HubService` single-hop skill dispatch, fallback, `coop_trust` | `coop-domain` (fleet policy) + `AgentBackend` adapters |
| **Process** | Temporal HTTP facade (`/fleets/{id}/runs*`) | `coop-temporal` (`fleet_client`) |

## Request Path (`POST /a2a`)

`bin/gateway.rs` (`trace_authorization_denials` middleware) → `http/routing.rs` → `HubService::handle_message_send` → `authorize` (`coop-identity`) → `authorize_fleet_target` (`coop-domain::Fleet`) → `check_tenant_alignment` → `dispatch_with_fallback` (`AgentBackend`) → `attach_trust` + `persist_result` (`coop-store`).

## Design Patterns Used (Idiomatic Rust — No Extra Ceremony)

| Pattern | Where in `coop-a2a` | Purpose |
| --- | --- | --- |
| **Adapter** | `adapters/{lindle,mas,mcp,peer}.rs` | Translates Lindle, MAS, MCP, and A2A Peer protocols into `AgentBackend`. |
| **Factory Method** | `agent_backend::build_backend()` | Instantiates the right `Arc<dyn AgentBackend>` from `AgentBackendConfig`. |
| **Facade** | `http/runs.rs`, `http/identity.rs`, `http/registry/` | Simple HTTP endpoints over `coop-temporal`, `coop-identity`, and `coop-store`. |
| **Proxy** | `hub/mod.rs` (`HubService`) | Controls access (AuthN, scope, fleet, tenant) and injects upstream secrets before forwarding. |
| **Singleton** | `adapters/http_base.rs::shared_http()`, `observability.rs::Langfuse::global()` | `OnceLock`-backed shared `reqwest::Client` (30s timeout) and optional Langfuse client. |
| **Strategy** | `HttpBackendBase::authed()` (`AuthStyle`) | Swaps outbound auth headers (`Bearer`, `BearerAndLindleHeader`, `McpSecret`) per backend. |
| **Template Method** | `adapters::dispatch_observed()` | Shared skill check + tracing span skeleton reused by `lindle`, `mas`, and `peer`. |
| **Chain of Responsibility** | `gateway.rs` middleware → `hub/` pipeline | Passes requests through denial tracing → AuthN/RBAC → fleet gate → tenant check → dispatch/fallback. |
