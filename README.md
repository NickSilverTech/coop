# Coop — Identity + A2A

**A2A phone line** so foreign agents can reach [Lindle](https://github.com/PiotrZak/Lindle) — Orleans Agents and/or Lindle MCP — with AuthN, identity **trust score**, and RBAC.

Not a YCA chat wrapper; YCA construction tools stay on YCA.

## Architecture

![Coop DDD architecture](./docs/architecture.svg)

```
Foreign A2A agent
        |
        v
 coop-gateway  -- AuthN + TrustScore + AuthZ
        |
        +-- Lindle Orleans  POST /agents/*
        +-- Lindle MCP      tools/call   (optional)
```

**Repo:** https://github.com/PiotrZak/coop

See [docs/ORCHESTRATOR.md](docs/ORCHESTRATOR.md). Langfuse: [docs/TODO_LANGFUSE.md](docs/TODO_LANGFUSE.md) (TODO only).

## Trust score

Identity-based bands (`Low` / `Medium` / `High`) from role + credential strength, plus a per-scope floor. Source: [`crates/coop-domain/src/trust.rs`](crates/coop-domain/src/trust.rs).

## RBAC

**Source of truth:** [`crates/coop-domain/src/rbac.rs`](crates/coop-domain/src/rbac.rs)

Scopes are independent `resource:verb` caps, assigned only to **skills that already exist**. Presets (`Read` / `Consult` / `Act` / `Admin`) are bundles — Admin does not imply Act. Every skill still returns an A2A [`Task`](crates/coop-domain/src/a2a.rs) envelope.

| Live skill | Scope | Preset |
|------------|-------|--------|
| `supplier.read` | `task:read` | Read |
| `investigate` | `agent:consult` | Consult |
| `negotiate` | `task:execute` | Act |
| `peer.message` | `message:send` | Act |

| Role | Presets | Can call |
|------|---------|----------|
| Reader | Read | `supplier.read` |
| Contributor | Read + Consult | + `investigate` |
| Operator | Read + Consult + Act | + `negotiate`, `peer.message` |
| Admin | Admin (empty for now) | none of the live skills |
| Service | all | everything |

Unknown skills are denied. Demo: `nego-a` / `nego-b` = Operator, `supplier-demo-key` = Reader, `gateway-service-key` = Service.

## Run locally

```bash
export AGENTS_SERVICE_URL=http://127.0.0.1:8080
export AGENTS_INTERNAL_SECRET=...          # Lindle Agents — never commit
# optional MCP:
# export LINDLE_MCP_URL=http://127.0.0.1:8000/mcp
# export MCP_SERVER_SECRET=...

cargo run -p coop-a2a --bin coop-gateway
cargo run -p coop-a2a --bin coop-demo
```

Agent Card: `GET http://127.0.0.1:7090/.well-known/agent.json`

## Crates (DDD)

| Layer | Crate | Role |
|-------|-------|------|
| Domain | `coop-domain` | RBAC + TrustScore + A2A types |
| Application | `coop-application` | Orchestrator + Orleans/MCP backend config |
| Infrastructure | `coop-identity` | Bearer AuthN |
| Presentation | `coop-a2a` | Gateway + demo client |
| Test | `coop-tests` | Cross-layer tests |

## CI / CD

See [docs/DEPLOY.md](docs/DEPLOY.md).

Apache-2.0.
