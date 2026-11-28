# Coop as A2A auth hub

**Purpose:** foreign agents authenticate to Coop; Coop routes to **any registered agent adapter**.

```text
Foreign A2A agent  --A2A-->  coop-gateway  --+--> AgentsHttp / MCP / peers
```

## Env

| Variable | Required | Role |
|----------|----------|------|
| `AGENTS_SERVICE_URL` | for AgentsHttp | Upstream base URL |
| `AGENTS_INTERNAL_SECRET` | with URL | Upstream secret |
| `COOP_AGENTS_SKILLS` | optional | Default `task.execute,task.read` |
| `COOP_MCP_URL` / `LINDLE_MCP_URL` | optional | MCP URL |
| `MCP_SERVER_SECRET` | with MCP | MCP secret |
| `COOP_MCP_SKILLS` | optional | Default `task.read` |
| `COOP_PEERS_JSON` | optional | A2A peer adapters |
| `COOP_OIDC_*` | optional | JWT AuthN |
| `COOP_MTLS_PROXY_HEADERS` | optional | mTLS proxy headers |

Listen: `127.0.0.1:7090`.

## Skill → scope

| Pattern | Scope |
|---------|-------|
| `*.read` | `task:read` |
| `*.consult` | `agent:consult` |
| `peer.message` | `tool:invoke` |
| other | `task:execute` |

Pass `params.target_agent` to pin an adapter.

## Trust

[`TrustScore`](../crates/coop-domain/src/trust.rs) from role + proof; responses may include `coop_trust`.

Langfuse: [TODO_LANGFUSE.md](./TODO_LANGFUSE.md) (doc only).
