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

Scopes are fine-grained `resource:verb` capabilities. They are **independent** — Admin does not imply Act.

**vs A2A `Task`:** every `message/send` returns a domain [`Task`](crates/coop-domain/src/a2a.rs) (protocol envelope). `task:*` scopes authorize workflow skills that produce those. Hub agent↔agent talk uses `message:send` (`peer.message`), not Admin scopes.

`Read` / `Consult` / `Act` / `Admin` are **presets**. Roles:

| Role | Presets | Can call `negotiate` / `peer.message`? |
|------|---------|----------------------------------------|
| Reader | Read | no |
| Contributor | Read + Consult | no |
| Operator | Read + Consult + Act | **yes** |
| Admin | Admin only | **no** (registry / audit / approve) |
| Service | all four | yes (hub machine) |

| Skill | Required scope | What it is |
|-------|----------------|------------|
| `supplier.read` | `task:read` | data skill → A2A Task |
| `negotiate` / `investigate` | `task:execute` | workflow skill → A2A Task |
| `peer.message` | `message:send` | agent↔agent via hub |

Unknown skills are denied. Demo keys: `nego-a` / `nego-b` = **Operator** (they communicate), `supplier-demo-key`=`Reader`, `gateway-service-key`=`Service`. Pure Admin alone cannot talk through the hub — give `Operator` (or both roles) to communicating agents.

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
