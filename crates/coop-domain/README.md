# `coop-domain`

Pure domain model for Coop — aggregates, value objects, RBAC, assurance, authorization contracts, and A2A message types.

## Modules

| Module | Responsibility |
|---|---|
| `rbac.rs` | `Scope`, `Role`, `PrincipalStatus`, `Principal`, and `Principal::authorize()` |
| `trust.rs` | `IdentityProof`, `AssuranceLevel`, `Scope::min_assurance()`, `Principal::decide_scope()` |
| `authz.rs` | `AuthenticationEvidence`, `AuthorizationRequest`, `AuthorizationDecision`, `AuthorizationVersion`, `DenialReason` |
| `fleet.rs` | `Fleet`, `FleetAgent`, `FleetRole` (systems-only), `FleetStatus`, `MemberStatus`, `validate_fleet_id()` |
| `a2a.rs` | `Task`, `TaskStatus`, `Message`, `Part`, `Artifact` |

## Architecture Notes
- **Single source of truth for AuthZ:** `Principal::authorize_with_assurance()` delegates directly to `Principal::decide_scope()` so permission checks, assurance thresholds, and `Admin` rules cannot diverge.
- **No network/storage I/O:** The only environment read is `assurance_relax_enabled()` (`COOP_DEV_ASSURANCE_RELAX`) for local development demos.
- **Wire stability:** Legacy aliases (`TrustScore`, `min_trust`, `trust_score`, `authorize_with_trust`) and legacy `"agent"` → `FleetRole::System` deserialization are preserved.
