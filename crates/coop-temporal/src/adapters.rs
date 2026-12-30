//! Outbound port & HTTP adapter for Coop (`/fleets`, `/a2a`).

use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use reqwest::{Client, RequestBuilder};
use serde::Serialize;
use serde_json::{json, Value};
use std::future::Future;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::domain::{Fleet, InvokeSkillArgs, RunSequenceArgs, SequenceStageResult};
use crate::error::{Error, Result};

/// Port — workflows/activities depend on this interface, not on HTTP details.
pub trait CoopGateway: Send + Sync {
    fn base_url(&self) -> &str;
    fn dry_run(&self) -> bool;

    fn load_fleet(&self, fleet_id: &str) -> impl Future<Output = Result<Fleet>> + Send;

    fn run_sequence(
        &self,
        args: RunSequenceArgs,
    ) -> impl Future<Output = Result<SequenceStageResult>> + Send;

    fn invoke_skill(&self, args: InvokeSkillArgs) -> impl Future<Output = Result<Value>> + Send;
}

#[derive(Clone)]
struct JwtAuthConfig {
    issuer: String,
    audience: String,
    subject: String,
    encoding_key: EncodingKey,
}

#[derive(Serialize)]
struct WorkerJwtClaims<'a> {
    iss: &'a str,
    aud: &'a str,
    sub: &'a str,
    iat: u64,
    exp: u64,
}

impl JwtAuthConfig {
    fn from_env() -> Option<Self> {
        let non_empty = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let issuer = non_empty("COOP_JWT_ISSUER");
        let audience = non_empty("COOP_JWT_AUDIENCE");
        let secret = non_empty("COOP_JWT_HS256_SECRET");
        match (issuer, audience, secret) {
            (Some(issuer), Some(audience), Some(secret)) => {
                let subject =
                    non_empty("COOP_JWT_SUBJECT").unwrap_or_else(|| "coop-gateway".into());
                tracing::info!(
                    issuer = %issuer,
                    audience = %audience,
                    subject = %subject,
                    "coop-temporal using HS256 JWT auth (medium assurance)"
                );
                Some(Self {
                    issuer,
                    audience,
                    subject,
                    encoding_key: EncodingKey::from_secret(secret.as_bytes()),
                })
            }
            (None, None, None) => None,
            _ => {
                tracing::warn!(
                    "partial COOP_JWT_* config ignored; set COOP_JWT_ISSUER, COOP_JWT_AUDIENCE, and COOP_JWT_HS256_SECRET together"
                );
                None
            }
        }
    }

    fn mint(&self) -> Result<String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let claims = WorkerJwtClaims {
            iss: &self.issuer,
            aud: &self.audience,
            sub: &self.subject,
            iat: now,
            exp: now + 300,
        };
        encode(&Header::new(Algorithm::HS256), &claims, &self.encoding_key)
            .map_err(|e| Error::a2a("auth", format!("failed to sign worker JWT: {e}")))
    }
}

#[derive(Clone)]
pub struct CoopHttpAdapter {
    http: Client,
    base_url: String,
    api_key: String,
    jwt: Option<JwtAuthConfig>,
    dry_run: bool,
}

impl CoopHttpAdapter {
    pub fn from_env() -> Self {
        let http = Client::builder()
            // Match provision_activity_opts() (300s) so onboarding.provision doesn't time out at 30s.
            .timeout(Duration::from_secs(300))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            base_url: std::env::var("COOP_BASE_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:7090".into())
                .trim_end_matches('/')
                .into(),
            api_key: std::env::var("COOP_API_KEY").unwrap_or_else(|_| "gateway-service-key".into()),
            jwt: JwtAuthConfig::from_env(),
            dry_run: crate::env_flag("COOP_DRY_RUN"),
        }
    }

    fn bearer_token(&self) -> String {
        if let Some(jwt) = &self.jwt {
            match jwt.mint() {
                Ok(token) => return token,
                Err(err) => {
                    tracing::error!(error = %err, "worker JWT signing failed; falling back to COOP_API_KEY");
                }
            }
        }
        self.api_key.clone()
    }

    fn authed(&self, req: RequestBuilder) -> RequestBuilder {
        req.header("Authorization", format!("Bearer {}", self.bearer_token()))
    }

    async fn a2a_send(&self, skill: &str, target_agent: &str, data: Value) -> Result<Value> {
        let res: Value = self
            .authed(self.http.post(format!("{}/a2a", self.base_url)))
            .json(&json!({
                "jsonrpc": "2.0",
                "id": uuid::Uuid::new_v4().to_string(),
                "method": "message/send",
                "params": {
                    "skill": skill,
                    "target_agent": target_agent,
                    "message": {
                        "role": "user",
                        "parts": [{ "kind": "data", "data": data }]
                    }
                }
            }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        if let Some(err) = res.get("error") {
            let msg = err
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("a2a error");
            return Err(Error::a2a(skill, msg));
        }
        Ok(res.get("result").cloned().unwrap_or(Value::Null))
    }
}

impl CoopGateway for CoopHttpAdapter {
    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn dry_run(&self) -> bool {
        self.dry_run
    }

    async fn load_fleet(&self, fleet_id: &str) -> Result<Fleet> {
        let res = self
            .authed(
                self.http
                    .get(format!("{}/fleets/{fleet_id}", self.base_url)),
            )
            .send()
            .await?
            .error_for_status()?;
        Fleet::from_json(fleet_id, &res.json().await?)
    }

    async fn run_sequence(&self, args: RunSequenceArgs) -> Result<SequenceStageResult> {
        let dry_run = args.dry_run || self.dry_run;
        let mut data = args.data;
        if let (Some(comment), Some(obj)) = (&args.review_comment, data.as_object_mut()) {
            obj.insert("reviewComment".into(), json!(comment));
        }
        if let Some(key) = &args.idempotency_key {
            if let Some(obj) = data.as_object_mut() {
                obj.insert("idempotencyKey".into(), json!(key));
            }
        }
        let body = json!({ "on": args.on, "dry_run": dry_run, "data": data });
        let task = self
            .a2a_send("procurement.sequence", "procurement-orchestrator", body)
            .await?;
        let stage = SequenceStageResult::from_task(&task, dry_run);
        if !stage.ok {
            let failed: Vec<_> = stage
                .hops
                .iter()
                .filter(|h| h.status.is_error())
                .map(|h| format!("{}:{}", h.skill, h.hop_id))
                .collect();
            return Err(Error::hop(failed.join(", ")));
        }
        Ok(stage)
    }

    async fn invoke_skill(&self, args: InvokeSkillArgs) -> Result<Value> {
        if self.dry_run {
            return Ok(json!({
                "status": "ok",
                "dryRun": true,
                "skill": args.skill,
                "tenantId": args.data.get("tenantId").cloned().unwrap_or(json!("acme")),
                "seedTier": args.data.get("seedTier").cloned().unwrap_or(json!("standard")),
                "seedSummary": { "dryRun": true }
            }));
        }
        let task = self
            .a2a_send(&args.skill, &args.target_agent, args.data)
            .await?;
        // Prefer nested data / artifact; else whole result.
        Ok(task
            .pointer("/status/message/parts/0/data")
            .or_else(|| task.pointer("/artifact/data"))
            .or_else(|| task.pointer("/artifacts/0/data"))
            .or_else(|| task.get("data"))
            .cloned()
            .unwrap_or(task))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{decode, DecodingKey, Validation};
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Decoded {
        iss: String,
        aud: String,
        sub: String,
        exp: u64,
        iat: u64,
    }

    #[test]
    fn jwt_mint_produces_valid_hs256_token() {
        let secret = "test-secret-for-unit-test";
        let cfg = JwtAuthConfig {
            issuer: "https://issuer.example".into(),
            audience: "coop-a2a".into(),
            subject: "coop-gateway".into(),
            encoding_key: EncodingKey::from_secret(secret.as_bytes()),
        };
        let token = cfg.mint().expect("mint jwt");
        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_issuer(&["https://issuer.example"]);
        validation.set_audience(&["coop-a2a"]);
        let data = decode::<Decoded>(
            &token,
            &DecodingKey::from_secret(secret.as_bytes()),
            &validation,
        )
        .expect("decode jwt");
        assert_eq!(data.claims.iss, "https://issuer.example");
        assert_eq!(data.claims.aud, "coop-a2a");
        assert_eq!(data.claims.sub, "coop-gateway");
        assert_eq!(data.claims.exp, data.claims.iat + 300);
    }
}
