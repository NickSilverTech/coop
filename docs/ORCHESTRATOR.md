# Coop as A2A auth hub

**Purpose:** foreign agents authenticate to Coop; Coop routes to **any registered agent adapter**.  
Full picture: [ARCHITECTURE.md](./ARCHITECTURE.md) (register → fleet → sequence / Temporal).

```text
Foreign A2A agent  --A2A-->  coop-gateway  --+--> AgentsHttp / MAS / MCP / peers / sequencer
```

## Env

**Full list:** [ENV.md](./ENV.md) (necessary vs optional).

Quick procurement demo: `AGENTS_SERVICE_URL` + `AGENTS_INTERNAL_SECRET` (+ optional `MAS_BASE_URL`). Sequencer and demo fleet are on by default.

### Procurement orchestrator (in-hub peer)

Registered as `target_agent=procurement-orchestrator`. **One skill:** `procurement.sequence` — runs caller-supplied hops against siblings. No hardcoded Flow 1/2 tables in Coop.

| Field | Role |
|-------|------|
| `sequence[]` | Required: `{id?, target_agent, skill, human_gate?}` |
| `dry_run` | Plan only (no upstream calls) |
| `data` / `steps.{id\|skill}` | Shared or per-hop payload |

Human gate (`human_gate: true`) **stops** the run (`awaiting_human`). After approval, call again with a **shorter** `sequence[]` (remaining hops only).

```bash
# Flow 2a draft — dry run
curl -s -X POST http://127.0.0.1:7090/a2a \
  -H 'Authorization: Bearer agent-a-demo-key' \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":"1","method":"message/send","params":{
    "skill":"procurement.sequence",
    "target_agent":"procurement-orchestrator",
    "message":{"role":"user","parts":[{"kind":"data","data":{
      "dry_run":true,
      "sequence":[
        {"id":"1","target_agent":"agents-http","skill":"contract.request"},
        {"id":"2","target_agent":"agents-http","skill":"contract.draft"},
        {"id":"3","target_agent":"agents-http","skill":"contract.dpa"},
        {"id":"4","target_agent":"human","skill":"human.review_drafts","human_gate":true}
      ]
    }}]}
  }}'
```

Example sequences: [TODO_PROCUREMENT.md](./TODO_PROCUREMENT.md).

### AgentsHttp (Lindle) — default skills

| Skill | Method | Upstream |
|-------|--------|----------|
| `investigate.execute` | POST | `/agents/investigate` |
| `investigate.read` | GET | `/agents/investigate/{tenantId}/{insightId}/{correlationId}` |
| `correlate.execute` | POST | `/agents/correlate` |
| `lindle.negotiate` | POST | `/agents/negotiate` |
| `portfolio.optimize` | POST | `/agents/optimize-portfolio` |
| `feedback.execute` | POST | `/agents/feedback` |
| `tenant_profile.read` | GET | `/agents/tenant-profile/{tenantId}` |
| `contract.request` | POST | `/agents/contract/request` |
| `contract.draft` | POST | `/agents/contract/draft` (MSA from data) |
| `contract.dpa` | POST | `/agents/contract/dpa` (DPA from data volumes/categories) |
| `contract.read` | GET | `/agents/contract/{tenantId}/{contractId}` |
| `runs.read` | GET | `/agents/runs` |
| `task.execute` / `task.read` | POST | legacy opaque `/agents/task.*` |

Path `{params}` come from message data (`tenantId` falls back to adapter default).

### MasHttp

`MasHttp` is a generic skill→`{method,path,query_only}` map. Defaults are procurement-sized (`vote`, `negotiate.*`, `finance.read`, …). Full MAS surface via override:

`MAS_ROUTES_JSON='[{"skills":["vote"],"method":"POST","path":"/decision/vote","query_only":true}]'`

### Vote

```bash
curl -s -X POST http://127.0.0.1:7090/a2a \
  -H 'Authorization: Bearer agent-a-demo-key' \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":"1","method":"message/send","params":{
    "skill":"vote","target_agent":"mas",
    "message":{"role":"user","parts":[{"kind":"data","data":{
      "decision":"Is migrating to terraform a good idea?",
      "pair_ids":["news1","reco1","ene1"]
    }}]}
  }}'
```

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

Langfuse: [TODO_LANGFUSE.md](./TODO_LANGFUSE.md).  
Procurement flows: [TODO_PROCUREMENT.md](./TODO_PROCUREMENT.md).  
Fleet / Temporal: [FLEET.md](./FLEET.md) · [PLAN_TEMPORAL.md](./PLAN_TEMPORAL.md).
