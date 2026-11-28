# Coop — Identity + A2A

A2A **auth hub**: agents authenticate here, then Coop routes to any registered `AgentBackend` (HTTP agents, MCP, peers, …).

```
Agent A ──┐
Agent B ──┼──► coop-gateway ──► adapters (by skill)
Agent N ──┘         │ AuthN + trust + RBAC
```

See [docs/ORCHESTRATOR.md](docs/ORCHESTRATOR.md). Langfuse: [docs/TODO_LANGFUSE.md](docs/TODO_LANGFUSE.md) (TODO only).

## RBAC

[`rbac.rs`](crates/coop-domain/src/rbac.rs) — `resource:verb` scopes; roles are preset bundles (**Admin ≠ Act**):

`Reader`→Read · `Contributor`→Read+Consult · `Operator`→+Act · `Admin`→Admin · `Service`→all

Skill → scope: `*.read` / `*.consult` / `peer.message`→`tool:invoke` / else→`task:execute`.

Demo keys: `agent-a-demo-key` / `agent-b-demo-key` (Operator), `reader-demo-key` (Reader), `gateway-service-key` (Service).

## Run

```bash
export AGENTS_SERVICE_URL=http://127.0.0.1:8080
export AGENTS_INTERNAL_SECRET=…   # never commit
# optional: COOP_MCP_URL + MCP_SERVER_SECRET
# optional: COOP_AGENTS_SKILLS=task.execute,task.read

cargo run -p coop-a2a --bin coop-gateway
cargo run -p coop-a2a --bin coop-demo
```

Agent Card: `GET http://127.0.0.1:7090/.well-known/agent.json`

## Crates

| Crate | Role |
|-------|------|
| `coop-domain` | RBAC + TrustScore + A2A Task/Message |
| `coop-application` | Backend registry config |
| `coop-identity` | AuthN |
| `coop-a2a` | Gateway + adapters + demo |
| `coop-tests` | Tests |

Apache-2.0
