# `coop-recipes`

Shared workflow hop recipes — defines *what* hops run in a journey (not *when*).

## Architecture (Clean Architecture)

| Layer | Files | Responsibility |
|---|---|---|
| `src/lib.rs` | `lib.rs` | Clean root facade re-exporting all layers & default procurement helpers |
| `src/domain/` | `outcome.rs`, `schema.rs`, `sequence.rs` | Value objects (`SequenceHop`, `ToolSchema`, `RunState`), arg shaping, quality reporting |
| `src/application/` | `mod.rs`, `briefing.rs` | `StaticCatalog`, `SequenceResolver`, `parse_hops`, `BriefingEngine` |
| `src/infrastructure.rs` | `infrastructure.rs` | MCP envelope extraction/classification, country & legal-suffix lookup tables |
| `src/procurement/` | `mod.rs`, `recipes.rs` | Built-in procurement recipe table (`PROCUREMENT_RECIPES`), `agents`, `events`, `rules`, and hop builders |
| `tests/` | `recipes.rs` | Integration tests covering resolution, briefing, and procurement journeys |

Root-level functions in `src/lib.rs` provide the default-wired procurement/MCP facade used by `coop-a2a` and `coop-temporal`.
