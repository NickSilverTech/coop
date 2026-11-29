# Coop

A2A **auth hub**: agents authenticate here, then Coop routes to any registered adapter (AgentsHttp, MCP, peers, …).

```
Agent A ──┐
Agent B ──┼──► coop-gateway ──► adapters (by target_agent or skill)
Agent N ──┘         │ AuthN + trust + RBAC
```

More: [docs/ORCHESTRATOR.md](docs/ORCHESTRATOR.md) · [docs/A2A_AUTH_AND_FLOW.md](docs/A2A_AUTH_AND_FLOW.md)

## RBAC

[`rbac.rs`](crates/coop-domain/src/rbac.rs) — `resource:verb` scopes; role presets (**Admin ≠ Act**).

Skill → scope: `*.read` / `*.consult` / `peer.message`→`tool:invoke` / else→`task:execute`.

Demo keys: `agent-a-demo-key` / `agent-b-demo-key` (Operator), `reader-demo-key` (Reader), `gateway-service-key` (Service).

## Run

```bash
export AGENTS_SERVICE_URL=http://127.0.0.1:8080
export AGENTS_INTERNAL_SECRET=…   # never commit
# optional: COOP_MCP_URL + MCP_SERVER_SECRET
# optional: COOP_PEERS_JSON='[{"id":"agent-a","url":"http://127.0.0.1:7091","secret":"…"}]'
# optional: MAS_BASE_URL=http://127.0.0.1:8000   # MultiAgentSystem FastAPI

cargo run -p coop-a2a --bin coop-gateway
cargo run -p coop-a2a --bin coop-demo
```

## Crates

| Crate | Role |
|-------|------|
| `coop-domain` | RBAC + TrustScore + A2A types |
| `coop-application` | Agent registry config |
| `coop-identity` | AuthN (secret / OAuth2 / OIDC / mTLS) |
| `coop-a2a` | Hub gateway + adapters |
| `coop-tests` | Tests |

Apache-2.0
