# A2A auth + gateway flow

1. Agent Card advertises Bearer (and optional OAuth2 / mTLS).
2. Caller sends `Authorization: Bearer …`.
3. `coop-identity` AuthN → `Principal`.
4. Domain: skill → [`Scope`](../crates/coop-domain/src/rbac.rs) by convention; role presets (Admin ≠ Act) + [`TrustScore`](../crates/coop-domain/src/trust.rs).
5. Hub routes by `target_agent` or skill priority to any `AgentBackend`.

```text
agent --A2A message/send--> coop-gateway
                              | AuthN → TrustScore → AuthZ
                              +--> adapters (AgentsHttp / MCP / peers)
```

Demo: `coop-demo` with `agent-a-demo-key`, skill `task.execute`.
