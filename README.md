# Coop

**Coop** is a generic **Agent-to-Agent (A2A) auth hub**: callers authenticate here, Coop enforces identity, assurance, RBAC, and fleet membership, and routes one skill to a registered backend adapter (`agents-http` → Lindle, `mas`, `mcp`, peers, or the demo-only sequencer).

**Ownership rule:** Auth, roster, and one-skill routing live in Coop. Durable *when*/human gates live in Temporal (`coop-temporal`). Deal truth and counterparties stay in Lindle. Clause drafting and negotiate reasoning run in the planned `coop-graph` crate, behind existing Coop skills; Lindle and MAS remain data and backend APIs. In-hop draft payloads may pass through Coop. Coop does not persist counterparties or contract aggregates.

## Documentation

| Category | Doc | Covers |
|----------|-----|--------|
| **Architecture** | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Bounded contexts, crate map, request flow, skill catalogs, Coop5 layers |
| **LangGraph & HITL** | [docs/LANGGRAPH.md](docs/LANGGRAPH.md) | Planned `coop-graph` graphs (G1–G3), Temporal `GateDecision` waits, approver identity |
| **Security & Data** | [docs/SECURITY_AND_DATA.md](docs/SECURITY_AND_DATA.md) | Identity, assurance vs authority, provisioning API, fleets, Redis `schema=2`, Iris eval |
| **Workflows & Procurement** | [docs/WORKFLOWS.md](docs/WORKFLOWS.md) | Operating model, Temporal workflows, LangGraph boundary, MCP backends, live & planned flows, orchestrator guards |
| **Operations** | [docs/OPERATIONS.md](docs/OPERATIONS.md) | Env vars, connect-first curls, health probes, GCP/Terraform, Temporal Cloud, CI/CD |
| **Marketing Docs Sharing** | [docs/MARKETING_SHARING.md](docs/MARKETING_SHARING.md) | Sharing a Claude-backed MCP endpoint for `Lindle-vault` marketing docs (BYOK & `share-with` rules) |
| **Roadmap** | [docs/ROADMAP.md](docs/ROADMAP.md) | Consolidated backlog across all 6 workstreams + Open Agentic Web checklist & GTM leftover |

---

## Architecture

### System overview

```mermaid
flowchart LR
  subgraph callers ["Callers"]
    OP["Operator / Peer / UI"]
    TW["coop-temporal worker\n(Process BC)"]
  end

  subgraph hub ["coop-gateway (Routing BC)"]
    CARD["GET /.well-known/agent.json"]
    API["POST /a2a · /agents/connect\n/fleets* · /identity/*"]
    GATE["Identity · Assurance\nRBAC · Fleet ACL"]
  end

  subgraph backends ["Registered Backends (connect-first)"]
    L["agents-http → Lindle"]
    M["mas → MultiAgentSystem"]
    MCP["mcp → Lindle · Pipeworx\nKendrickjr · Zavora bridges"]
    SEQ["procurement-orchestrator\n(demo only)"]
  end

  REDIS[("Redis hub store\nschema=2")]
  TC[("Temporal Server /\nTemporal Cloud")]

  OP --> API
  TW -->|"HTTP /a2a · GET /fleets\n(Service key)"| API
  TW <--> TC
  API --> GATE
  GATE --> L
  GATE --> M
  GATE --> MCP
  GATE --> SEQ
  REDIS <-->|"auth · fleets · agents\nresults · runs · audit"| GATE
  CARD -.-> API
```

### Bounded contexts

| BC | Responsibility | Crates |
|----|----------------|--------|
| **Identity** | AuthN (API key / OIDC / mTLS), `Principal`, `Role`, `Scope`, `AssuranceLevel` (proof strength ≠ permissions) | `coop-identity`, `coop-store` auth |
| **Registry** | Agents, connect-first roster, systems-only fleets, skill→route & skill→scope catalogs | `coop-registry`, `coop-store` agents/fleets |
| **Routing** | `coop-gateway`: membership AuthZ, one-skill dispatch, thin adapters | `coop-a2a` |
| **Process** | Temporal workflows, durable waits, human gates, timers | `coop-temporal` |
| **Reasoning** *(planned)* | G1–G3 LangGraph behind existing skills; Lindle/MAS as backends | `coop-graph` |
| **Shared kernels** | Domain types (RBAC, trust, fleet, A2A) & DDD hop recipes | `coop-domain`, `coop-recipes` |

### AuthN / AuthZ pipeline

Every protected call evaluates the same gate at the operation boundary (no blanket Admin/Service bypass):

```mermaid
flowchart LR
  REQ["Authorization: Bearer"] --> AUTHN["1. AuthN\n(mTLS → JWT → API key)"]
  AUTHN --> ID["2. Identity\n(principal + agent map)"]
  ID --> ASSUR["3. Assurance\n(from proof only)"]
  ASSUR --> PERM["4. Permission\n(scope ∧ min assurance)"]
  PERM --> FLEET["5. Fleet ACL\n(active co-members\nor fleet_grants)"]
  FLEET --> DISP["6. Dispatch\n(adapter hop)"]
  DISP --> OUT["7. Audit STREAM\n+ coop:result:*"]
```

- **Proof never grants authority:** `SharedSecret` stays `Low` assurance even for Admin; `mTLS` never upgrades Reader permissions.
- **Fail closed:** Disabled principal, revoked credential, suspended fleet/member, or Redis outage (when `COOP_REQUIRE_REDIS=1`) denies immediately.

### Temporal journey spine

```mermaid
flowchart LR
  PP["PrePilotAnalysis\n(-1 intake)"] -->|"child workflow\non approve"| OB["TenantOnboarding\n(0 demo tenant)"]
  OB --> CJ["CapabilityJourney\n(discover → audit)"]
  CJ --> CP["ContractPipeline\n(draft → negotiate → close)"]
```

- `PrePilotAnalysis` and `TenantOnboarding` are implemented (with `300s` HTTP/activity timeouts for `onboarding.provision` and no unused `heartbeat_timeout`; see [docs/WORKFLOWS.md](docs/WORKFLOWS.md)).
- `ContractPipeline` executes `contract.request` → `contract.draft` → `contract.dpa` directly on `agents-http` (no retired `procurement-orchestrator`), waits at `human.review_drafts`, and tags every hop with `workflow_id`.
- Procurement recipes in [crates/coop-recipes/README.md](crates/coop-recipes/README.md) use per-supplier `exa` / `web_search_exa` `foreach` hops for market discovery.
- Results persist in Redis using **one folder per workflow run** (`coop:run:{fleet}:{tenant}:{suffix}` + chronological `:steps` hash with `workflow_name`, `last_agent`, and `last_backend`; see [crates/coop-store/README.md](crates/coop-store/README.md)).
- Optional HS256 JWT AuthN (`COOP_JWT_ISSUER`, `COOP_JWT_AUDIENCE`, `COOP_JWT_HS256_SECRET`) grants `Medium` assurance for `POST /fleets/{id}/runs`.

### `coop-recipes` (DDD + SOLID)

Hop definitions (*what*, not *when*) are shared by `coop-temporal` and the demo sequencer, with no hardcoded recipe `match` blocks:

```mermaid
flowchart TB
  subgraph workflows ["Built-in & Custom Workflows"]
    PROC["procurement\n(signals · capability · tenant · contracts\n+ rules::arg_rules / briefing_rules)"]
    DYN["DynamicCatalog\n(JSON / runtime specs)"]
  end

  subgraph app ["application (workflow-agnostic)"]
    CAT["StaticCatalog · CompositeCatalog"]
    RES["SequenceResolver"]
    BR["BriefingEngine"]
    CAT --> RES
  end

  subgraph domain ["domain (model + object-safe ports)"]
    VO["SequenceHop · ForeachSpec · RecipeSpec\nQualityCounts · ToolSchema · ArgRules"]
    PORTS["RecipeCatalog · CountryResolver\nNameNormalizer · PayloadExtractor\nPayloadClassifier"]
  end

  subgraph infra ["infrastructure (adapters)"]
    MCP_A["McpPayloadExtractor\nMcpPayloadClassifier"]
    REF["TableCountryResolver\nSuffixNameNormalizer"]
  end

  PROC -.->|feeds| CAT
  DYN -.->|implements| PORTS
  CAT -.->|implements| PORTS
  MCP_A -.->|implements| PORTS
  REF -.->|implements| PORTS
  RES --> PORTS
  BR --> PORTS
```

| Category | Module | Events |
|----------|--------|--------|
| **Signals** | `procurement::signals` | `risk.renewal.market_scan` (alias: `capability.journey.basic`) |
| **Capability** | `procurement::capability` | `capability.journey` |
| **Tenant scenarios** | `procurement::tenant` | `tenant.renewal_watch`, `tenant.supplier_risk`, `tenant.concentration`, `tenant.obligation_audit` |
| **Contract pipeline** | `procurement::contracts` | `contract.pipeline.draft` → `contract.pipeline.negotiate` → `contract.pipeline.close` |

---

## Quick start

### Docker (Coop + Redis + Temporal + worker)

```bash
./scripts/up.sh          # Redis + coop-gateway :7090 + Temporal :7233 / UI :8088 + worker
./scripts/demo-draft.sh  # ContractPipeline draft → human review gate
./scripts/down.sh
```

```bash
curl -s http://127.0.0.1:7090/health   # liveness
curl -s http://127.0.0.1:7090/ready    # Redis · Temporal · agents · MCP connectors (503 if not ready)
```

### Local cargo

```bash
cargo run -p coop-a2a --bin coop-gateway   # http://127.0.0.1:7090/
```

### Connect backends (runtime)

Gateway boots with **empty** backends; legacy env seeds (`AGENTS_*`, `MAS_*`, `COOP_MCP_URL`, `COOP_PEERS_JSON`, `COOP_FLEETS_JSON`) are ignored.

Demo keys (local only, seeded into empty Redis): `admin-demo-key` (Admin), `gateway-service-key` (Service), `operator-demo-key` (Operator), `reader-demo-key` (Reader).

```bash
# 1. Create fleet (recommended when COOP_ALLOW_IMPLICIT_FLEET_CREATE=0)
curl -sS -X POST http://127.0.0.1:7090/fleets \
  -H 'Authorization: Bearer gateway-service-key' -H 'Content-Type: application/json' \
  -d '{"id":"procurement","name":"ProcureIQ"}'

# 2. Register backend onto fleet (agent:register + High assurance; use COOP_DEV_ASSURANCE_RELAX=1 locally)
curl -sS -X POST http://127.0.0.1:7090/agents/connect \
  -H 'Authorization: Bearer gateway-service-key' -H 'Content-Type: application/json' \
  -d '{"kind":"agents_http","base_url":"http://127.0.0.1:8080","auth_secret":"…","fleet_id":"procurement"}'
```

### Procurement MCPs & demo sequences

| Backend id | Role | Upstream |
|------------|------|----------|
| `mcp-lindle` | **Source** — tenant Neo4j graph (`X-Tenant-ID`) | `{AGENTS_SERVICE_URL}/mcp` |
| `pipeworx` | **Sink** — live OCDS public procurement | `https://gateway.pipeworx.io/open-contracting/mcp/` |
| `mcp-enterprise-proc` | Sink — policy / RFQ / budget (bridged) | `kendrickjr/procurement-mcp-server` |
| `mcp-zavora-proc` | Sink — S2P sandbox (bridged) | `zavora-ai/mcp-procurement` |
| `mcp-zavora-supplier` | Sink — SRM sandbox (bridged) | `zavora-ai/mcp-supplier` |

- Local stack + bridges + smoke: `./scripts/up-procurement-mcp.sh` then `./scripts/run-capability-journey-acme.sh`.
- Full skill lists, briefing/fallback rules, planned action flows, and orchestrator honesty guards (Issues [#46](https://github.com/PiotrZak/coop/issues/46)–[#61](https://github.com/PiotrZak/coop/issues/61)): **[docs/WORKFLOWS.md](docs/WORKFLOWS.md)**.

```bash
# Example: 5-hop risk & renewal market scan (pass data.tenant_id; add "dry_run": true to plan only)
curl -sS -X POST http://127.0.0.1:7090/a2a \
  -H 'Authorization: Bearer gateway-service-key' -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":"scan","method":"message/send","params":{
    "skill":"procurement.sequence",
    "target_agent":"procurement-orchestrator",
    "message":{"role":"user","parts":[{"kind":"data","data":{
      "on":"risk.renewal.market_scan",
      "data":{"tenant_id":"acme","limit":5}
    }}]}
  }}'
# Inspect stored hop summary:
# docker compose exec -T redis redis-cli HGET coop:result:scan hops_json
```

---

## Key environment & deployment

| Area | Local (`./scripts/up.sh`) | Production (GCP) |
|------|---------------------------|------------------|
| Gateway | `127.0.0.1:7090` | Cloud Run `coop-a2a` |
| Temporal | Compose `:7233` / UI `:8088` | **Temporal Cloud** (`TEMPORAL_API_KEY` + TLS) |
| Worker | Compose `temporal-worker` | Cloud Run `coop-temporal-worker` |
| Redis | Compose Redis | Managed **Redis Cloud** (`COOP_REQUIRE_REDIS=1`) |

Key toggles: `COOP_REDIS_URL`, `COOP_SECRETS_KEK`, `COOP_REQUIRE_REDIS`, `COOP_PROCUREMENT_ORCHESTRATOR` (default off in prod), `COOP_DEV_ASSURANCE_RELAX` & `COOP_DEV_OPEN_FLEETS` (**keep off in prod**). Full env reference, Terraform, Secret Manager, and CI/CD: **[docs/OPERATIONS.md](docs/OPERATIONS.md)**.

---

## Workspace crates

| Crate | Role |
|-------|------|
| `coop-domain` | Shared kernel — RBAC, `AssuranceLevel`, A2A types, `Fleet`, `AuthorizationDecision` |
| `coop-registry` | Registry BC — skill→route catalogs, skill→scope, `RegistryConfig` |
| `coop-recipes` | Shared kernel — DDD/SOLID hop recipes (`domain`, `application`, `infrastructure`, `procurement`) |
| `coop-identity` | Identity BC — AuthN (API key / OAuth2 / OIDC / mTLS) |
| `coop-store` | Redis `schema=2` store — auth, agents, fleets, results, runs, audit stream |
| `coop-a2a` | Routing BC — `coop-gateway`, adapters (`agents-http`, `mas`, `mcp`, peers), demo sequencer |
| `coop-graph` | Planned reasoning crate — G1–G3 LangGraph behind existing skills; calls Lindle/MAS as backends |
| `coop-temporal` | Process BC — worker (`PrePilotAnalysis`, `TenantOnboarding`, `ContractPipeline`) + CLIs |
| `coop-tests` | Integration & security-invariant tests |

## Open Agentic Web & Vault Alignment

- **Hackathon submission:** **11 Jan 2027 16:00 UTC** (keep the live site up **11–18 Jan** minimum; see [docs/ROADMAP.md §7](docs/ROADMAP.md#7-open-agentic-web-submission--gtm-leftover)).
- **Shared strategy vault:** `PiotrZak/Lindle-vault` (`Initiatives/Coop/` and `Initiatives/Marketing/`).
- **BYOK API key rule:** Keep server keys on the server only; visitor/judge LLM keys (Anthropic/Claude, OpenAI, Otari) stay in the browser (`crates/coop-a2a/static/runtime/byok.js`) and go directly to the provider/router—never to `coop-gateway`.
- **Sharing a Claude instance for marketing docs:** See [docs/MARKETING_SHARING.md](docs/MARKETING_SHARING.md) for the isolated `marketing-docs` fleet, `POST /agents/connect` MCP pattern, and `share-with` boundaries.

## Testing

```bash
cargo test -p coop-recipes
cargo test -p coop-temporal
cargo test -p coop-a2a --bin coop-gateway smoke_mcp
```

Apache-2.0
