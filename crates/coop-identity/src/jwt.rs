//! OAuth2 + OpenID Connect JWT AuthN (HS256 secret or JWKS).
//!
//! JWT validates iss/aud/sig/exp only. Authority comes from the Identity directory
//! mapped by `sub` — token role claims are not authoritative (PLAN_AUTH_TRUST).

use anyhow::{bail, Result};
use coop_domain::IdentityProof;
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::Deserialize;

#[derive(Clone)]
pub struct JwtAuth {
    issuer: String,
    audience: String,
    keys: Vec<DecodingKey>,
    alg: Algorithm,
}

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    nonce: Option<String>,
    #[serde(default)]
    token_use: Option<String>,
    #[serde(default)]
    amr: Option<Vec<String>>,
    #[serde(default)]
    auth_time: Option<u64>,
    #[serde(default)]
    scope: Option<String>,
}

/// Validated JWT subject + proof (no Principal — map via Identity directory).
#[derive(Debug, Clone)]
pub struct ValidatedJwt {
    pub subject: String,
    pub proof: IdentityProof,
}

impl JwtAuth {
    /// HS256 JWT verifier.
    pub fn hs256(issuer: impl Into<String>, audience: impl Into<String>, secret: &[u8]) -> Self {
        Self {
            issuer: issuer.into(),
            audience: audience.into(),
            keys: vec![DecodingKey::from_secret(secret)],
            alg: Algorithm::HS256,
        }
    }

    /// Validate signature / iss / aud / exp. Does **not** invent roles from claims.
    pub fn validate(&self, token: &str) -> Result<ValidatedJwt> {
        let mut validation = Validation::new(self.alg);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.audience]);

        let mut last_err = None;
        for key in &self.keys {
            match decode::<Claims>(token, key, &validation) {
                Ok(data) => {
                    return Ok(ValidatedJwt {
                        proof: classify_proof(&data.claims),
                        subject: data.claims.sub,
                    });
                }
                Err(e) => last_err = Some(e),
            }
        }
        bail!(
            "JWT validation failed: {}",
            last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no keys".into())
        )
    }
}

fn classify_proof(claims: &Claims) -> IdentityProof {
    let token_use = claims.token_use.as_deref().unwrap_or("");
    let scope = claims.scope.as_deref().unwrap_or("");
    let oidc = token_use == "id_token"
        || claims.nonce.is_some()
        || claims.auth_time.is_some()
        || claims.amr.is_some()
        || scope.split_whitespace().any(|s| s == "openid");
    if oidc {
        IdentityProof::OpenIdConnect
    } else {
        IdentityProof::OAuth2
    }
}

pub(crate) fn is_jwt_bearer(token: &str) -> bool {
    let mut parts = token.split('.');
    parts.next().is_some()
        && parts.next().is_some()
        && parts.next().is_some()
        && parts.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{encode, EncodingKey, Header};

    #[derive(serde::Serialize)]
    struct TestClaims {
        sub: String,
        iss: String,
        aud: String,
        exp: usize,
    }

    #[test]
    fn rejects_wrong_audience() {
        let auth = JwtAuth::hs256("https://issuer.test", "coop-gateway", b"secret");
        let claims = TestClaims {
            sub: "agent-a".into(),
            iss: "https://issuer.test".into(),
            aud: "wrong-aud".into(),
            exp: usize::MAX / 2,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(b"secret"),
        )
        .unwrap();
        let err = auth.validate(&token).unwrap_err().to_string();
        assert!(
            err.to_ascii_lowercase().contains("aud")
                || err.to_ascii_lowercase().contains("audience")
                || err.contains("JWT validation failed"),
            "err={err}"
        );
    }

    #[test]
    fn accepts_matching_audience() {
        let auth = JwtAuth::hs256("https://issuer.test", "coop-gateway", b"secret");
        let claims = TestClaims {
            sub: "agent-a".into(),
            iss: "https://issuer.test".into(),
            aud: "coop-gateway".into(),
            exp: usize::MAX / 2,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(b"secret"),
        )
        .unwrap();
        let v = auth.validate(&token).unwrap();
        assert_eq!(v.subject, "agent-a");
    }
}
