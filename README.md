# Coop

A2A **auth hub**: agents authenticate here; Coop routes to registered adapters (AgentsHttp, MAS, MCP, peers, in-hub sequencer).

```text
agent-a / agent-b ──┐
service / Temporal ─┼──► coop-gateway ──► agents-http · mas · …
                    │      AuthN + trust + RBAC
                    │      GET /fleets  (roster only)
```

See [docs/ORCHESTRATOR.md](docs/ORCHESTRATOR.md) for skills, fleets, and env.

## RBAC

[`rbac.rs`](crates/coop-domain/src/rbac.rs) — `resource:verb` scopes; role presets (**Admin ≠ Act**).

Skill → scope: `*.read` / `*.consult` / `peer.message`→`tool:invoke` / else→`task:execute`.

Demo keys: `agent-a-demo-key` / `agent-b-demo-key` (Operator), `reader-demo-key` (Reader), `gateway-service-key` (Service).

## Run

```bash
export AGENTS_SERVICE_URL=http://127.0.0.1:8080
export AGENTS_INTERNAL_SECRET=…   # never commit
# optional: MAS_BASE_URL=http://127.0.0.1:8000
# optional: COOP_FLEETS_JSON='[…]'   # else demo fleet "procurement" when sequencer on
# optional: COOP_PROCUREMENT_ORCHESTRATOR=0  # disable in-hub sequencer

cargo run -p coop-a2a --bin coop-gateway
cargo run -p coop-a2a --bin coop-demo
```

## Crates

| Crate | Role |
|-------|------|
| `coop-domain` | RBAC · Trust · A2A types · **Fleet** |
| `coop-application` | Adapter + fleet config from env |
| `coop-identity` | AuthN (secret / OAuth2 / OIDC / mTLS) |
| `coop-a2a` | Gateway + adapters + `procurement.sequence` |
| `coop-tests` | Tests |

Apache-2.0
