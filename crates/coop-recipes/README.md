# `coop-recipes`

Shared workflow hop recipes — defines *what* hops run in a journey (not *when*).

## Architecture (Clean Architecture)

| Layer | Files | Responsibility |
|---|---|---|
| `domain/` | `outcome.rs`, `schema.rs`, `sequence.rs` | Value objects (`SequenceHop`, `ToolSchema`, `RunState`), arg shaping, quality reporting |
| `application/` | `catalog.rs`, `resolver.rs`, `briefing.rs` | `StaticCatalog`, `SequenceResolver`, `BriefingEngine` |
| `infrastructure/` | `mcp_payload.rs`, `reference_data.rs` | MCP envelope extraction/classification, country & legal-suffix lookup tables |
| `procurement/` | `mod.rs`, `recipes.rs` | Built-in procurement recipe table (`PROCUREMENT_RECIPES`), `agents`, `events`, `rules`, and hop builders |

Root-level functions in `src/lib.rs` provide the default-wired procurement/MCP facade used by `coop-a2a` and `coop-temporal`.
