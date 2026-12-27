# `coop-identity`

Authentication (AuthN) infrastructure for Coop over `coop-domain`: verifies mTLS proxy headers, OAuth2/OIDC JWTs, and shared-secret API keys, then resolves a canonical `Principal` through pluggable lookup ports.

> [!NOTE]
> `coop-identity` follows **Clean Architecture** (ports & adapters), not full DDD inside this crate: domain entities and invariants (`Principal`, `Role`, `Scope`, `AssuranceLevel`, `AuthorizationDecision`) already live in `coop-domain`, while `coop-identity` handles credential verification and directory lookup.

## Architecture

```mermaid
flowchart LR
    Headers["HTTP Headers\n(mTLS · Bearer JWT · API Key)"] --> Auth["IdentityAuth (auth.rs)\nPrecedence & conflict check"]
    Auth --> Ports["Ports (lib.rs)\nSharedSecretLookup · MtlsLookup"]
    Auth --> Jwt["JwtAuth (jwt.rs)\nHS256 / JWKS RS256"]
    Auth --> MtlsHdr["MtlsDirectory (mtls.rs)\nProxy header parser"]
    Ports --> Redis["coop-store (CoopStore)\nProduction Redis lookup"]
    Ports --> Mem["ApiKeyDirectory / MtlsDirectory\nIn-memory test/dev lookup"]
    Auth --> Domain["coop-domain\nPrincipal + AssuranceLevel + Scope"]
```

## Modules

| File | Layer | Responsibility |
|---|---|---|
| `lib.rs` | Ports & Exports | Re-exports `coop-domain` auth types, `AuthScheme`, `SharedSecretLookup`, `MtlsLookup` |
| `auth.rs` | Use-Case / Orchestrator | `IdentityAuth`: authenticates headers (`mTLS → JWT → SharedSecret`), rejects forged/conflicting credentials, delegates AuthZ to `Principal` |
| `jwt.rs` | Adapter | `JwtAuth`: validates `iss`, `aud`, `exp`, and signature (HS256 or JWKS RS256) and classifies `OpenIdConnect` vs `OAuth2` proof |
| `mtls.rs` | Adapter | `MtlsDirectory`: parses verified TLS-terminator proxy headers (`CN` extraction) and provides an in-memory `MtlsLookup` |
| `directory.rs` | Adapter | `ApiKeyDirectory`: in-memory `SharedSecretLookup` with key revocation and principal disabling (used in unit/integration tests) |

## How AuthN Works (`IdentityAuth::authenticate`)

1. **Anti-spoofing guard**: if mTLS is disabled (`mtls: None`) and the caller sends proxy client-cert headers (`x-ssl-client-verify`, `x-ssl-client-dn`, etc.), the request is rejected (`CredentialInvalid`).
2. **Collect all presented credentials**:
   - **mTLS**: extracts verified `CN` / subject and resolves via `MtlsLookup::lookup_subject`.
   - **JWT Bearer**: validates signature/`iss`/`aud`/`exp` via `JwtAuth`, then resolves `sub` via `SharedSecretLookup::by_agent_id` (JWT role claims are **never** trusted as authority).
   - **Shared Secret**: resolves `Authorization: Bearer <token>` and/or `X-API-Key: <token>` via `SharedSecretLookup::lookup`.
3. **Conflict check**: if multiple credentials are presented and resolve to different `agent_id`s, fail closed (`CredentialInvalid`).
4. **Precedence**: when all presented credentials agree on `agent_id`, precedence is `mTLS (High) → JWT (Medium) → SharedSecret (Low)`.
5. **Active check**: disabled principals fail closed (`PrincipalDisabled`).

## Environment Variables

- `COOP_OIDC_ISSUER` — enables JWT AuthN when non-empty
- `COOP_OIDC_AUDIENCE` — expected JWT `aud` (defaults to `coop-gateway`)
- `COOP_OIDC_HS256_SECRET` — HS256 shared secret (optional; otherwise fetches JWKS)
- `COOP_OIDC_JWKS_URL` — JWKS endpoint (defaults to `{COOP_OIDC_ISSUER}/.well-known/jwks.json`)
- `COOP_MTLS_PROXY_HEADERS` — `1`/`true`/`yes` enables in-memory `MtlsDirectory::from_env()`

## Testing

```bash
cargo test -p coop-identity
```
