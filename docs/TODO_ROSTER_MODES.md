# TODO — Roster Modes of Operability

Checklist for adding **modes of operability** to Coop's agent & fleet roster (`coop-domain`, `coop-a2a`, `coop-store`, `coop-temporal`), evaluated against the nine agentic architecture concepts.

**Related:** [ARCHITECTURE.md](./ARCHITECTURE.md) · [WORKFLOWS.md](./WORKFLOWS.md) · [LANGGRAPH.md](./LANGGRAPH.md) · [SECURITY_AND_DATA.md](./SECURITY_AND_DATA.md) · [ROADMAP.md](./ROADMAP.md)

---

## 1. Concept-to-Coop Fit Assessment

| Concept | Matches Coop? | How it fits Coop's Roster |
| --- | --- | --- |
| **Skills** | **Yes** | Lazy-load only the task's `skill_refs` / MCP tool schemas at dispatch instead of exposing the entire fleet toolset. |
| **Harness engineering** | **Yes** | Per-dispatch execution envelope on roster agents: `allowed_tools`, RBAC/scope rules (`coop-identity`), and `max_steps` / feedback limits. |
| **Context layer** | **Already core** | Maps directly to Coop's tenant boundary (`principal.tenant_id`, `fleet_grants`, `X-Tenant-ID`) — enforcing *only what the agent may read*. |
| **Loop engineering** | **Yes** | Bounded `Goal → Agent → Done?` reprompt loop (`max_loops`) before escalating to a Temporal `GateDecision`. |
| **Graph engineering** | **Yes** | Directed multi-agent handoffs across roster roles (e.g. `Researcher → Writer → Reviewer` with send-back edges), backed by LangGraph / `coop-temporal`. |
| **Interoperable context** | **Yes** | Portable `ContextPack` (`knowledge_refs`, `skill_refs`, `tenant_id`) so any two agents in the roster can hand off and share identical context. |
| **Company brain** | **Partial** | Federated read mode across registered MCPs (`lindle`, `exa`) and `coop:result:*` history — Lindle remains the system of record for deal/procurement truth. |
| **LLM knowledge base** | **Partial** | Optional synthesis of raw task traces/notes into structured summaries in `coop-store` (not a replacement for Lindle/Neo4j). |
| **Knowledge factory (Curator)** | **Partial** | Background verification mode (`curator`) scanning `audit` + `coop:result:*` flags to catch stale or conflicting outputs. |

---

## 2. Roster Modes to Support (`CoopMode`)

Every roster entry (`AgentCard` / fleet member) and dispatch (`POST /a2a`, `POST /fleets/{id}/runs`) can declare supported/requested modes of operability:

- `direct` — Single-hop A2A / MCP dispatch (default, existing behavior).
- `skills` — Lazy-loads only `skill_refs` needed for the current task.
- `harness` — Enforces `allowed_tools`, RBAC rules, and `max_steps` budget.
- `context_layer` — Applies strict tenant/grant read projection before invocation.
- `loop` — Runs bounded `Goal → Agent → Done?` cycles up to `max_loops`.
- `graph` — Executes multi-role handoffs (`Researcher → Writer → Reviewer`) with send-back support.
- `company_brain` — Federated read-only query across connected MCPs + `coop-store`.
- `curator` — Background verification over `audit` streams and `coop:result:*` flags.
- `interoperable` — Attaches a standard `ContextPack` so context transfers cleanly between roster agents.

---

## 3. TODO Checklist

### A. Roster & Domain Contract (`coop-domain`, `coop-registry`)
- [ ] Define `CoopMode` enum (`direct`, `skills`, `harness`, `context_layer`, `loop`, `graph`, `company_brain`, `curator`, `interoperable`) and `ModeConfig` in `coop-domain`.
- [ ] Add `supported_modes: Vec<CoopMode>` to roster agent entries / `AgentCard` capabilities (`GET /.well-known/agent.json`).
- [ ] Accept optional `mode` and `mode_config` on `POST /a2a` and `POST /fleets/{id}/runs` (defaulting to `direct` for backwards compatibility).

### B. Guardrail Modes (`coop-a2a`, `coop-identity`)
- [ ] **`skills` mode:** Filter MCP `tools/list` and skill instructions to `mode_config.skill_refs` per hop; record `loaded_skills` in `coop:result:{task_id}`.
- [ ] **`harness` mode:** Enforce `allowed_tools` allowlist + `max_steps` cap + `coop-identity` scope check; log policy denials to `audit`.
- [ ] **`context_layer` mode:** Project inbound task data through `tenant_id` + `fleet_grants` read rules before agent execution.

### C. Orchestration Modes (`coop-a2a`, `coop-temporal`)
- [ ] **`loop` mode:** Implement bounded `Goal → Agent → Done?` evaluator (`max_loops`, hard cap e.g. 10) with per-iteration trace in `coop:run:{workflow_id}`.
- [ ] **`graph` mode:** Support role-based handoffs (`Researcher → Writer → Reviewer`) with bounded send-back edges and durable waits in `coop-temporal`.

### D. Knowledge & Portability Modes (`coop-store`, `coop-recipes`)
- [ ] **`interoperable` mode:** Define `ContextPack` schema (`tenant_id`, `skill_refs`, `knowledge_refs`, `artifact_refs`) so swapped/new roster agents receive identical context.
- [ ] **`company_brain` mode:** Read-only fan-out query across connected MCPs (`lindle`, `exa`) and `coop:result:*`.
- [ ] **`curator` mode:** Background check over `audit` + `coop:result:*` flags to mark stale or contradictory entries.

### E. Verification (`coop-tests`)
- [ ] Serde backwards-compatibility tests when `mode` is omitted (`Direct` default).
- [ ] `harness` tool-allowlist denial and `max_steps` enforcement tests.
- [ ] `loop` termination test at `max_loops` and `context_layer` tenant-isolation test.
