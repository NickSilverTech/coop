# Coop as A2A auth hub

**Purpose:** foreign agents authenticate to Coop; Coop routes to **any registered agent adapter**.

```text
Foreign A2A agent  --A2A-->  coop-gateway  --+--> AgentsHttp  /agents/{skill}
                                             +--> MCP         tools/call
                                             +--> peers       (optional)
```

## Env

| Variable | Required | Role |
|----------|----------|------|
| `AGENTS_SERVICE_URL` | for AgentsHttp | Upstream agents base URL |
| `AGENTS_INTERNAL_SECRET` | with URL | Upstream auth secret |
| `COOP_AGENTS_SKILLS` | optional | Comma skills (default `task.execute,task.read`) |
| `COOP_MCP_URL` / `LINDLE_MCP_URL` | optional | MCP base URL |
| `MCP_SERVER_SECRET` | with MCP URL | MCP shared secret |
| `COOP_MCP_SKILLS` | optional | Comma skills (default `task.read`) |

Listen: `127.0.0.1:7090`.

## Skill → scope (hub)

| Skill pattern | Scope |
|---------------|-------|
| `*.read` | `task:read` |
| `*.consult` | `agent:consult` |
| `peer.message` | `tool:invoke` |
| other | `task:execute` |

Adapters own skill strings; hub only classifies them for AuthZ.

## Trust

[`TrustScore`](../crates/coop-domain/src/trust.rs) from role + proof; per-scope floor. Responses may include `coop_trust`.

## Observability

Langfuse: [TODO_LANGFUSE.md](./TODO_LANGFUSE.md) (doc only).
