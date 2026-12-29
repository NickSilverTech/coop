# Sharing a Claude Instance for Marketing Documentation

This guide defines a **connect-first** Coop flow that lets a team member, freelancer, or partner share their own Claude-backed MCP endpoint (or agent) so collaborators can query and draft against **shareable** Lindle marketing documentation (`PiotrZak/Lindle-vault`).

It uses Coop's existing Identity, Fleet ACL, and `POST /agents/connect` primitives—no new gateway endpoints are required—and enforces two hard boundaries from the vault:

1. **BYOK API key rule** ([Open Agentic Web Office Hour FAQ, Dec 17, 2026](./ROADMAP.md#7-open-agentic-web-submission--gtm-leftover)): a visitor's or judge's LLM key stays in the browser and goes directly to the provider/router—**never** to the Coop server.
2. **Vault `share-with` boundary**: notes marked `share-with: none` (and secrets / production tenant data) must never be exposed by the shared MCP server.

---

## 1. Choose the Right Sharing Path

| Path | What is shared | Where the Claude/Anthropic key lives | Use when |
| --- | --- | --- | --- |
| **A. Browser BYOK** (`crates/coop-a2a/static/runtime/byok.js`) | Nothing on the server; each user enters their own key in the UI | Browser `localStorage` / `sessionStorage` only (sent directly to provider/router) | Interactive testing by judges or visitors in the Coop web UI |
| **B. Connect-first MCP peer** (`POST /agents/connect`) | An **MCP endpoint URL** + endpoint token (not the raw Anthropic key) | Inside the owner's own MCP server / Claude host | Sharing a live Claude instance over Coop with RBAC, fleet isolation, receipts, and instant revocation |

> **Never** pass a raw Anthropic/Claude API key as `auth_secret` in `POST /agents/connect`. The `auth_secret` field is only for authenticating Coop's HTTP call to the owner's MCP endpoint (`auth_style: "bearer"` or `"mcp_secret"`).

---

## 2. Vault Content Boundary (`PiotrZak/Lindle-vault`)

Before exposing any Obsidian notes behind the shared MCP server, configure its allowlist to match the vault's sharing rules (`README.md` and note frontmatter in `Lindle-vault`):

| Tier | Paths / Examples | Expose via shared MCP? |
| --- | --- | --- |
| **Shareable marketing canon** | `Initiatives/Marketing/Marketing.md`, `ICP.md`, `Marketing KPIs and Metrics.md`, `Market Intelligence Report — notes.md`, `Quick Win B2B Sales — notes.md`, `Competitors/`, `Outreach/`, `Prospects — Q4 pipeline.md`, `Lindle One-Pager.pdf` | **Yes** (read-only) |
| **Named-recipient docs** (`share-with: <name>`) | `Freelance/Brief — Subh Samota (pre-agreement).md` (`Subh Samota`), `Freelance/Brief — Vitória Pinheiro (pre-agreement).md`, `Freelance/Update — Vitória 2026-12-17.md`, `Freelance/Budget — Vitória payment schedule.md` (`Vitória`) | **Only** on a principal/fleet scoped to that named person |
| **Private / excluded** | `Freelance/Expectations — Piotr (private).md` (`share-with: none`), `.env` and keys, personal `Strategies` vault outside the `Lindle-vault/Initiatives` symlink, live CLM/ERP/tenant data | **No — deny at the MCP server** |

> [!CAUTION]
> Keep `marketing-docs` on a **separate fleet** from `procurement` so marketing collaborators and freelancers can never dispatch procurement skills or read tenant graph data.

---

## 3. Connect-First Flow (`marketing-docs` Fleet)

```mermaid
flowchart LR
  OWNER["Claude Instance Owner\n(hosts MCP over HTTPS)"] -->|"1. tools/list + health check"| CONN["POST /agents/connect\n(kind: mcp, fleet: marketing-docs)"]
  ADMIN["Coop Admin\n(High assurance)"] -->|"2. Create fleet + Reader/Consultant principal"| HUB["coop-gateway"]
  USER["Collaborator / Freelancer\n(time-boxed API key)"] -->|"3. POST /a2a\nskill: marketing.read / marketing.consult"| HUB
  HUB -->|"4. AuthN + RBAC + Fleet ACL"| OWNER
  HUB -->|"5. Audit STREAM + coop:result:*"| REDIS[("Redis schema=2")]
```

### Step 1 — Create an isolated fleet (`policy` / `fleet:create`, `High` assurance)

```bash
curl -sS -X POST "$COOP_URL/fleets" \
  -H "Authorization: Bearer $COOP_ADMIN_KEY" \
  -H "Content-Type: application/json" \
  -d '{"id":"marketing-docs","name":"Lindle Marketing Docs"}'
```

*(For local dev only, `COOP_DEV_ASSURANCE_RELAX=1` lets a SharedSecret key satisfy `High` assurance. In production, use mTLS.)*

### Step 2 — Provision a least-privilege principal & time-boxed API key

Grant **`Reader`** (for `*.read` → `task:read`) or **`Consultant`** (adds `agent:consult` for `*.consult`). Do **not** grant `Admin`, `Operator`, or `Service`.

```bash
# Create principal bound to the marketing-docs tenant label
curl -sS -X POST "$COOP_URL/identity/principals" \
  -H "Authorization: Bearer $COOP_ADMIN_KEY" \
  -H "Content-Type: application/json" \
  -d '{
    "id": "marketing-collaborator",
    "tenant_id": "marketing-docs",
    "roles": ["consultant"]
  }'

# Mint API key (plaintext returned once; stored SHA-256 only)
curl -sS -X POST "$COOP_URL/identity/principals/marketing-collaborator/credentials/api" \
  -H "Authorization: Bearer $COOP_ADMIN_KEY" \
  -H "Content-Type: application/json" \
  -d '{"label": "marketing-docs-share"}'
```

Add the collaborator's mapped agent/member onto `marketing-docs` via `PUT /fleets/marketing-docs/members/{agent}` with `If-Match: "{revision}"` (see [API.md §1](./API.md#1-endpoint-reference)).

### Step 3 — Connect the owner's Claude-backed MCP endpoint

The owner's MCP server should expose read-only tools matching Coop's skill→scope convention (`coop-registry::for_skill`):

- `marketing.read` → requires `task:read` (`Low` assurance)
- `marketing.consult` → requires `agent:consult` (`Low` assurance)

Connect it using `auth_style: "bearer"` (or `"mcp_secret"`) and an endpoint-scoped token—**never** the owner's raw Claude API key:

```bash
curl -sS -X POST "$COOP_URL/agents/connect" \
  -H "Authorization: Bearer $COOP_SERVICE_KEY" \
  -H "Content-Type: application/json" \
  -d '{
    "kind": "mcp",
    "id": "claude-marketing-docs",
    "base_url": "https://your-claude-mcp.example.com/mcp",
    "auth_secret": "$ENDPOINT_BEARER_TOKEN",
    "auth_style": "bearer",
    "fleet_id": "marketing-docs"
  }'
```

Coop verifies reachability, discovers tools via `tools/list`, encrypts `auth_secret` with `COOP_SECRETS_KEK` in Redis, and registers `claude-marketing-docs` as an active member of `marketing-docs`.

### Step 4 — Call one skill and capture the receipt

```bash
curl -sS -X POST "$COOP_URL/a2a" \
  -H "Authorization: Bearer $COLLABORATOR_API_KEY" \
  -H "Content-Type: application/json" \
  -d '{
    "jsonrpc": "2.0",
    "id": "mkt-1",
    "method": "message/send",
    "params": {
      "skill": "marketing.consult",
      "target_agent": "claude-marketing-docs",
      "fleet_id": "marketing-docs",
      "message": {
        "role": "user",
        "parts": [{
          "kind": "data",
          "data": {
            "question": "Summarize our ICP and key positioning against Pivot and Fragment.",
            "sources": ["ICP.md", "Competitors/Positioning.md"]
          }
        }]
      }
    }
  }'
```

Every call writes an audit entry to `coop:audit:events` and stores the result under `coop:result:mkt-1` (readable with `GET /results/mkt-1` by principals with `task:read` and fleet access).

### Step 5 — Revoke immediately when done

```bash
# Revoke the API key by SHA-256 hash
curl -sS -X POST "$COOP_URL/identity/credentials/api/{hash}/revoke" \
  -H "Authorization: Bearer $COOP_ADMIN_KEY"

# Or suspend the member/backend on the fleet (blocks new /a2a calls immediately)
curl -sS -X DELETE "$COOP_URL/fleets/marketing-docs/members/claude-marketing-docs" \
  -H "Authorization: Bearer $COOP_ADMIN_KEY" \
  -H 'If-Match: "{revision}"'
```

---

## 4. Relationship to the GTM Sandbox & Non-Goals

This flow reuses the same primitives planned for the post-hackathon **GTM sandbox** (`Lindle-vault/Initiatives/Coop/Coop — Brief for Piotr.md` §7): an isolated fleet, time-boxed skill-scoped API keys, illustrative/shareable-only data, and a clear audit receipt.

**Explicit non-goals:**
- Storing or proxying a visitor's or owner's raw Anthropic/Claude API key on `coop-gateway`.
- Serving `share-with: none` notes (`Expectations — Piotr (private).md`), `.env` files, or production CLM/ERP records.
- Allowing marketing-fleet callers to execute `procurement` skills, auto-send outreach, or trigger payments.
