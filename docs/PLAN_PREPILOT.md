# Plan — Pre-pilot Analysis (Temporal)

**Status:** planned (not implemented)  
**Workflow:** **PrePilotAnalysis** — ask → collect → conclude Lindle fit  
**Related:** [PROCUREMENT_PROCESS.md](./PROCUREMENT_PROCESS.md) · [TODO_PROCUREMENT.md](./TODO_PROCUREMENT.md) · [PLAN_TEMPORAL.md](./PLAN_TEMPORAL.md) · [ARCHITECTURE.md](./ARCHITECTURE.md)

## Why this workflow

Before a Lindle Enterprise Pilot, operators need a durable intake that:

1. **Asks** structured pilot / market questions  
2. **Collects** answers over days (multi-stakeholder, reminders)  
3. **Concludes** how Lindle matches the prospect’s pain, stack, and buying map  

In-hub `procurement.sequence` is the wrong tool (no durable wait). This is a **Temporal** workflow that runs **before** CapabilityJourney / ContractPipeline.

```text
PrePilotAnalysis  →  (optional) CapabilityJourney  →  ContractPipeline
     ask/collect/conclude              first signals           governed action
```

Coop stays auth + route. Temporal owns *when* questions are posed and answers land. Lindle/MAS produce analysis text; Coop does not store deal content long-term.

---

## Outcome

| Produce | Meaning |
|---------|---------|
| Answer pack | Structured answers to report + interview questions |
| Pain / stack map | Tied to [PROCUREMENT_PROCESS.md](./PROCUREMENT_PROCESS.md) stages where possible |
| Buying map | Who feels pain / uses / influences / approves budget |
| **Lindle fit conclusion** | Where Lindle intelligence saves time, reduces risk, or improves a decision — with gaps called out |
| Pilot go / no-go brief | Evidence that would justify a paid pilot |

---

## Architecture

Same pattern as [PLAN_TEMPORAL.md](./PLAN_TEMPORAL.md): worker outside `coop-gateway`; activities via Coop `/a2a`.

```text
Operator / UI ──start──► Temporal PrePilotAnalysis
                              │
                    ask / remind / await answers
                              │
                    Coop message/send ──► mas (interview / synthesize)
                                       └► agents-http (optional persist / tenant profile)
                              │
                    signal AnswerBatch / StakeholderDone
                              │
                    conclude activity → Lindle-fit report artifact
```

**Workflow id:** `proc:{fleetId}:prepilot:{runKey}`  
**Task queue:** `procurement` (or dedicated `prepilot`)

### Start input (sketch)

```json
{
  "fleet_id": "procurement",
  "run_key": "prepilot:acme-2026-q1",
  "company": "Acme",
  "region": "DACH",
  "company_size": "mid-market",
  "sector": "manufacturing",
  "stakeholders": [
    { "id": "proc-lead", "role": "procurement", "actor": "agent-a" },
    { "id": "cfo", "role": "finance", "actor": "agent-b" }
  ],
  "question_sets": ["report", "interview"]
}
```

---

## Phases

```mermaid
stateDiagram-v2
  [*] --> Brief
  Brief --> AskReport: package ready
  AskReport --> CollectReport: questions issued
  CollectReport --> AskInterview: report answers in
  AskInterview --> CollectInterview: questions issued
  CollectInterview --> Synthesize: interview answers in
  Synthesize --> AwaitReview: draft conclusion
  AwaitReview --> Completed: approve
  AwaitReview --> Synthesize: changes
  AwaitReview --> Rejected: reject
  CollectReport --> TimedOut: timer
  CollectInterview --> TimedOut: timer
```

| Phase | What happens | Temporal |
|-------|--------------|----------|
| **Brief** | Load fleet; bind stakeholder actors; fix question sets | activities |
| **Ask (report)** | Present “Questions for Pilot (from report)” | activity + optional notify |
| **Collect (report)** | Await answer batches per stakeholder / section | **gate / signals** + remind |
| **Ask (interview)** | Present “Suggested Pilot questions” | activity |
| **Collect (interview)** | Await narrative answers | **gate / signals** + remind |
| **Synthesize** | MAS/Lindle: cluster answers → Lindle-fit conclusion | activities |
| **Review** | Operator approves / requests changes on the brief | **gate** |

---

## Question bank

### A — Questions for Pilot (from report)

Issued in **Ask (report)**. Answers should cite market / role when known.

| # | Question | Collects |
|---|----------|----------|
| A1 | Which pain points are common across markets, and which depend on regulation, supplier structure, digital maturity, or sector? | Common vs conditional pains |
| A2 | In which regions and company sizes is supplier-data quality perceived as an urgent problem? | Urgency by region / size |
| A3 | Which ERP, P2P, CLM, and supplier-management systems appear among the ICPs Lindle intends to serve? | Stack inventory |
| A4 | Who experiences the pain, who uses the solution, who influences the purchase, and who approves the budget in each target market? | Buying committee map |
| A5 | What differences exist between priorities stated by Procurement professionals and priorities perceived by Finance, IT, and leadership? | Role priority deltas |
| A6 | What concrete evidence would demonstrate that Lindle’s intelligence saves time, reduces risk, or improves a decision? | Success / proof criteria |

### B — Suggested Pilot questions (interview)

Issued in **Ask (interview)**. Prefer recent, concrete stories.

| # | Question | Collects |
|---|----------|----------|
| B1 | Tell me about the last time you lacked information to make a purchasing decision. | Incident narrative |
| B2 | How did you find and verify that information? | Search / verify path |
| B3 | Which spreadsheets, systems, and people did you need to consult? | Shadow IT + humans |
| B4 | How long did it take, and what happened because of the delay? | Time + cost of delay |
| B5 | What happens when someone does not use the official system? | Bypass / risk |
| B6 | Which tool was implemented and later stopped being used? Why? | Adoption failure |
| B7 | Who notices the problem, who chooses the solution, and who approves the budget? | Buyer map (local) |
| B8 | What would need to improve to justify a paid pilot? | Pilot bar |

Answers are opaque JSON blobs on signals — Coop does not model RFQ/INS types.

### Signal sketch

```json
{
  "gateId": "prepilot.collect_report",
  "decision": "submit",
  "actor": "agent-a",
  "stakeholderId": "proc-lead",
  "answers": {
    "A1": "…",
    "A2": "…",
    "A3": ["SAP", "Coupa", "…"]
  }
}
```

Interview gate: `prepilot.collect_interview`. Review gate: `prepilot.review_conclusion` (`approve` | `reject` | `changes`).

---

## Synthesis — Lindle match

**Synthesize** activity input: full answer pack + company brief + optional [PROCUREMENT_PROCESS.md](./PROCUREMENT_PROCESS.md) stage tags.

**Must produce** (artifact via MAS report assist and/or Lindle persist):

| Section | Content |
|---------|---------|
| Pain summary | Top pains; which are cross-market vs local (reg / suppliers / maturity / sector) |
| Data urgency | Where supplier-data quality is urgent (region × size) |
| Stack fit | ERP / P2P / CLM / SRM named vs Lindle ICP + Zero-Friction (read-only connect) |
| Buying map | Experiencer / user / influencer / budget approver |
| Priority gaps | Procurement vs Finance / IT / leadership |
| Proof bar | Evidence that would show time saved / risk reduced / better decisions |
| **Lindle match** | Where Lindle covers the picture (capability + contract journeys); explicit **gaps** (e.g. receipt, invoice/pay) |
| Pilot recommendation | Go / conditional / no-go + what must improve for a paid pilot |

```text
Answers
  → cluster by process stage (need → analysis)
  → map to Lindle: insights / contracts / persist / negotiate assist
  → map to Coop: capability.journey · contract.pipeline
  → call out stages Lindle does not own (payment, ERP write-back)
  → executive brief
```

---

## Coop / Temporal integration

| Piece | Role |
|-------|------|
| Fleet | Roster for who may submit answers / approve brief |
| Activities | `message/send` to `mas` (ask copy, synthesize) and optionally `agents-http` (`tenant_profile.read`, persist) |
| Gates | Collect + review; timers remind → escalate → `TimedOut` |
| Demo path | Optional later: in-hub `on: prepilot.analysis` dry-run — **not** required for v1 |

Suggested skills (Lindle/MAS-owned strings; Coop routes only):

| Skill | Phase |
|-------|-------|
| `prepilot.ask` | Issue question pack |
| `prepilot.synthesize` | Build Lindle-fit conclusion |
| `raport.consult` / persist | Final brief (reuse readout hops when ready) |

### Timers (default)

| Gate | Remind | Escalate | Timeout |
|------|--------|----------|---------|
| Collect report | 2d | 5d | 14d |
| Collect interview | 2d | 5d | 14d |
| Review conclusion | 1d | 3d | 7d |

---

## Implementation steps

| Step | Do | Done when |
|------|----|-----------|
| P0 | Domain types: input, answer pack, conclusion artifact (in `coop-temporal` or sibling) | Start CLI accepts prepilot payload |
| P1 | Workflow: Brief → Ask report → Collect → Ask interview → Collect | Signals fill answer pack |
| P2 | Synthesize activity via Coop → MAS (and optional Lindle persist) | JSON brief with Lindle-match section |
| P3 | Review gate + timers | Approve completes; timeout → `TimedOut` |
| P4 | Docs + demo script | Operator can run one company end-to-end |

**Order vs other Temporal work:** after ContractPipeline draft gate is proven ([PLAN_TEMPORAL.md](./PLAN_TEMPORAL.md)); can ship before CapabilityJourney.

---

## Non-goals (v1)

- Not a replacement for CapabilityJourney or ContractPipeline  
- No ERP / P2P write-back  
- No RFQ/INS payload types in Coop  
- No requirement to cover all 10 process stages in one interview  
- No Temporal SDK inside `coop-gateway`

## Done when

1. One PrePilotAnalysis run collects report + interview answers via durable signals  
2. Synthesize produces a Lindle-fit conclusion from those answers  
3. Operator review gate is in Temporal history  
4. Brief points at process-stage pains ([PROCUREMENT_PROCESS.md](./PROCUREMENT_PROCESS.md)) and next pilot motion (capability / contract)
