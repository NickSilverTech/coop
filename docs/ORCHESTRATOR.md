# Coop as A2A edge over Lindle

**Purpose:** foreign agents talk **A2A** to Coop; Coop calls **Lindle Orleans** and/or **Lindle MCP**.  
YCA construction tools are out of scope.

```text
Foreign A2A agent  --A2A-->  coop-gateway  --+--> Lindle /agents/*  (Orleans)
                                             +--> Lindle /mcp         (tools/call)
```

## Env

| Variable | Required | Role |
|----------|----------|------|
| `AGENTS_SERVICE_URL` | for Orleans skills | Orleans Agents base URL |
| `AGENTS_INTERNAL_SECRET` | with URL | Bearer / `X-Lindle-Agents-Secret` |
| `LINDLE_MCP_URL` | optional | Lindle Backend MCP URL (e.g. `http://127.0.0.1:8000/mcp`) |
| `MCP_SERVER_SECRET` | with MCP URL | Same secret YCA uses for `/mcp` |

Listen: `127.0.0.1:7090` (`--addr` to override).

## Skill map

| A2A skill (adapter-local) | Hub scope (convention) | Example backend |
|---------------------------|------------------------|-----------------|
| `*.read` e.g. `supplier.read` | `task:read` | Lindle MCP / Orleans |
| `*.consult` | `agent:consult` | any AgentBackend |
| other e.g. `negotiate` | `task:execute` | Lindle Orleans |
| `peer.message` | `message:send` | A2A peer adapter |

## Trust score

After AuthN, Coop computes an identity-based [`TrustScore`](../crates/coop-domain/src/trust.rs) (`Untrusted`/`Low`/`Medium`/`High`) from role + proof strength, then enforces a per-skill floor. Attached on responses as `coop_trust`.

## Observability

Langfuse: planned — see [TODO_LANGFUSE.md](./TODO_LANGFUSE.md) (doc only).
