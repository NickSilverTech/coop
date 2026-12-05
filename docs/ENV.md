# Environment variables

**Related:** [ARCHITECTURE.md](./ARCHITECTURE.md) · [ORCHESTRATOR.md](./ORCHESTRATOR.md)

## Necessary (pick a stack)

Gateway needs **at least one upstream** (sequencer alone is not enough). Demo API keys are built-in.

### Lindle (contract / insights)

| Variable | Required together | Purpose |
|----------|-------------------|---------|
| `AGENTS_SERVICE_URL` | with secret | Lindle Agents → adapter `agents-http` |
| `AGENTS_INTERNAL_SECRET` | with URL | Bearer + `X-Lindle-Agents-Secret` |

### MAS (vote / negotiate assist)

| Variable | Required together | Purpose |
|----------|-------------------|---------|
| `MAS_BASE_URL` | with secret | MAS FastAPI → adapter `mas` |
| `MAS_SECRET` | with URL | Bearer |

### Minimum examples

```bash
# Lindle only
export AGENTS_SERVICE_URL=http://127.0.0.1:8080
export AGENTS_INTERNAL_SECRET=dev-secret

# Lindle + MAS (capability journey + contract pipeline demos)
export AGENTS_SERVICE_URL=http://127.0.0.1:8080
export AGENTS_INTERNAL_SECRET=dev-secret
export MAS_BASE_URL=http://127.0.0.1:8000
export MAS_SECRET=mas-local
```

Then: `cargo run -p coop-a2a --bin coop-gateway`

Auth: `Authorization: Bearer agent-a-demo-key` (or `agent-b-demo-key`).

---

## Optional

| Variable | Default | Purpose |
|----------|---------|---------|
| `COOP_PROCUREMENT_ORCHESTRATOR` | **on** | In-hub `procurement.sequence` |
| `COOP_FLEETS_JSON` | demo fleet `procurement` if sequencer on | Fleet roster |
| `COOP_PEERS_JSON` | none | Extra A2A peers |
| `COOP_MCP_URL` + `MCP_SERVER_SECRET` | none | MCP adapter |
| `COOP_OIDC_*` / `COOP_MTLS_PROXY_HEADERS` | off | JWT / mTLS AuthN |
| `EXA_MCP_URL` + `EXA_API_KEY` | none | **Planned** — Exa system backend ([PLAN_EXA.md](./PLAN_EXA.md)); not wired yet |

Skill→route maps are **fixed in code** (see `backends/lindle.rs`, `backends/mas.rs`). Journey recipes: `journey.rs`.

---

## Not required

| Concern | How it works |
|---------|----------------|
| Demo principals | Built-in keys in `ApiKeyDirectory::demo()` |
| Demo fleet | Auto `procurement` when sequencer enabled |
| Sequencer | On unless `COOP_PROCUREMENT_ORCHESTRATOR=0` |
