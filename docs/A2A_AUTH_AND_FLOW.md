# A2A auth + gateway flow

1. Agent Card advertises Bearer (and optional OAuth2 / mTLS).
2. Caller sends `Authorization: Bearer …`.
3. `coop-identity` maps key → `Principal`.
4. Domain: skill → [`Scope`](../crates/coop-domain/src/rbac.rs) by convention; role presets (Admin ≠ Act) + [`TrustScore`](../crates/coop-domain/src/trust.rs).
5. Gateway dispatches to any `AgentBackend` that advertises the skill.

```text
agent --A2A message/send--> coop-gateway
                              | AuthN → TrustScore → AuthZ
                              +--> AgentsHttp / MCP / peers
```

Demo: `coop-demo` → `http://127.0.0.1:7090` with `agent-a-demo-key`, skill `task.execute`.
