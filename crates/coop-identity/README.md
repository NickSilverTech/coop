# `coop-identity`

Authentication (AuthN) infrastructure for Coop over `coop-domain`: verifies mTLS proxy headers, OAuth2/OIDC JWTs, and shared-secret API keys, then resolves a canonical `Principal` through pluggable lookup ports.

> [!NOTE]
> `coop-identity` follows **Clean Architecture** (3 files = 3 layers: **Ports** · **Use Case** · **Adapters**). Domain entities and trust/RBAC invariants (`Principal`, `Role`, `Scope`, `AssuranceLevel`, `AuthorizationDecision`) live in `coop-domain`.

## Architecture

```mermaid
flowchart LR
    Headers["HTTP Headers\n(mTLS · Bearer JWT · API Key)"] --> Auth["IdentityAuth (auth.rs)\nPrecedence & conflict check"]
    Auth --> Ports["Ports (lib.rs)\nSharedSecretLookup · MtlsLookup"]
    Auth --> Adapters["Adapters (providers.rs)\nJwtAuth · MtlsDirectory · ApiKeyDirectory"]
    Ports --> Redis["coop-store (CoopStore)\nProduction Redis lookup"]
    Ports --> Adapters
    Auth --> Domain["coop-domain\nPrincipal + AssuranceLevel + Scope"]
```

## Modules

| File | Layer | Responsibility |
|---|---|---|
| `lib.rs` | Ports & Exports | Re-exports `coop-domain` auth types, `AuthScheme`, `SharedSecretLookup`, `MtlsLookup` |
| `auth.rs` | Use-Case / Orchestrator | `IdentityAuth`: authenticates headers (`mTLS → JWT → SharedSecret`), rejects forged/conflicting credentials, delegates AuthZ to `Principal` |
| `providers.rs` | Adapters | `ApiKeyDirectory` (in-memory `SharedSecretLookup`), `MtlsDirectory` (proxy header parser + `MtlsLookup`), `JwtAuth` (HS256 verifier) |

## How AuthN Works (`IdentityAuth::authenticate`)

1. **Anti-spoofing guard**: if mTLS is disabled (`mtls: None`) and the caller sends proxy client-cert headers (`x-ssl-client-verify`, `x-ssl-client-dn`, etc.), the request is rejected (`CredentialInvalid`).
2. **Collect all presented credentials**:
   - **mTLS**: extracts verified `CN` / subject and resolves via `MtlsLookup::lookup_subject`.
   - **JWT Bearer**: validates signature/`iss`/`aud`/`exp` via `JwtAuth`, then resolves `sub` via `SharedSecretLookup::by_agent_id` (JWT role claims are **never** trusted as authority).
   - **Shared Secret**: resolves `Authorization: Bearer <token>` and/or `X-API-Key: <token>` via `SharedSecretLookup::lookup`.
3. **Conflict check**: if multiple credentials are presented and resolve to different `agent_id`s, fail closed (`CredentialInvalid`).
4. **Precedence**: when all presented credentials agree on `agent_id`, precedence is `mTLS (High) → JWT (Medium) → SharedSecret (Low)`.
5. **Active check**: disabled principals fail closed (`PrincipalDisabled`).

## Testing

```bash
cargo test -p coop-identity
```
