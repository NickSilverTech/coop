//! Langfuse observability via OTLP/HTTP JSON (Langfuse v4).
//!
//! Optional — off when `LANGFUSE_SECRET_KEY` or `LANGFUSE_PROJECT_ID`/`LANGFUSE_PUBLIC_KEY`
//! is unset. Soft-fails on network errors and redacts secret keys from payloads.

use serde_json::{json, Value};
use std::future::Future;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

tokio::task_local! {
    static SPAN_CTX: SpanCtx;
}

#[derive(Clone)]
struct SpanCtx {
    trace_id: String,
    span_id: String,
}

#[derive(Clone, Default)]
pub struct SpanAttrs {
    pub metadata: Value,
    pub input: Option<Value>,
    pub output: Option<Value>,
    pub level: Option<&'static str>,
    pub status_message: Option<String>,
    pub tags: Vec<String>,
    pub user_id: Option<String>,
    pub session_id: Option<String>,
}

/// Mutable handle so callers can attach output / errors after the work finishes.
/// When Langfuse is disabled, holds `None` so updates are zero-cost no-ops.
#[derive(Clone)]
pub struct SpanSink(Option<Arc<Mutex<SpanAttrs>>>);

impl SpanSink {
    pub fn is_enabled(&self) -> bool {
        self.0.is_some()
    }

    pub fn set_output(&self, output: Value) {
        if let Some(inner) = &self.0 {
            if let Ok(mut g) = inner.lock() {
                g.output = Some(output);
            }
        }
    }

    pub fn set_output_with(&self, f: impl FnOnce() -> Value) {
        if self.0.is_some() {
            self.set_output(f());
        }
    }

    pub fn set_error(&self, message: impl Into<String>) {
        if let Some(inner) = &self.0 {
            if let Ok(mut g) = inner.lock() {
                g.level = Some("ERROR");
                g.status_message = Some(message.into());
            }
        }
    }

    pub fn merge_metadata(&self, extra: Value) {
        if let Some(inner) = &self.0 {
            if let Ok(mut g) = inner.lock() {
                if let (Some(dst), Some(src)) = (g.metadata.as_object_mut(), extra.as_object()) {
                    for (k, v) in src {
                        dst.insert(k.clone(), v.clone());
                    }
                }
            }
        }
    }
}

#[derive(Clone)]
struct Langfuse {
    http: reqwest::Client,
    secret_key: String,
    project_id: String,
    base_url: String,
}

static CLIENT: OnceLock<Option<Arc<Langfuse>>> = OnceLock::new();

use crate::env_nonempty;

impl Langfuse {
    fn global() -> Option<Arc<Self>> {
        CLIENT
            .get_or_init(|| Self::from_env().map(Arc::new))
            .clone()
    }

    fn from_env() -> Option<Self> {
        let secret_key = env_nonempty("LANGFUSE_SECRET_KEY")?;
        let project_id =
            env_nonempty("LANGFUSE_PROJECT_ID").or_else(|| env_nonempty("LANGFUSE_PUBLIC_KEY"))?;
        let base_url = env_nonempty("LANGFUSE_BASE_URL")
            .map(|s| s.trim_end_matches('/').to_string())
            .unwrap_or_else(|| "https://cloud.langfuse.com".into());
        tracing::info!(%base_url, "Langfuse OTEL observability enabled");
        Some(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .ok()?,
            secret_key,
            project_id,
            base_url,
        })
    }

    fn export_fire_and_forget(&self, spans: Vec<Value>) {
        if spans.is_empty() {
            return;
        }
        let this = self.clone();
        tokio::spawn(async move {
            if let Err(e) = this.export(spans).await {
                tracing::debug!(error = %e, "langfuse otel export skipped");
            }
        });
    }

    async fn export(&self, spans: Vec<Value>) -> anyhow::Result<()> {
        let url = format!("{}/api/public/otel/v1/traces", self.base_url);
        let body = json!({
            "resourceSpans": [{
                "resource": {
                    "attributes": [
                        otel_str("service.name", "coop-gateway"),
                        otel_str("telemetry.sdk.language", "rust"),
                        otel_str("telemetry.sdk.name", "coop"),
                    ]
                },
                "scopeSpans": [{
                    "scope": { "name": "coop", "version": env!("CARGO_PKG_VERSION") },
                    "spans": spans
                }]
            }]
        });
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.secret_key))
            .header("langfuse-project-id", &self.project_id)
            .header("x-langfuse-ingestion-version", "4")
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            anyhow::bail!("langfuse otel {status}: {text}");
        }
        Ok(())
    }
}

fn otel_str(key: &str, value: &str) -> Value {
    json!({ "key": key, "value": { "stringValue": value } })
}

fn now_nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

fn new_trace_id() -> String {
    Uuid::new_v4().simple().to_string()
}

fn new_span_id() -> String {
    format!("{:016x}", Uuid::new_v4().as_u128() as u64)
}

fn redact_value(v: &Value) -> Value {
    const MAX_ARRAY: usize = 500;
    const MAX_STRING: usize = 100_000;
    const DENY: &[&str] = &[
        "authorization",
        "auth_secret",
        "api_key",
        "apikey",
        "password",
        "secret",
        "token",
        "bearer",
    ];
    match v {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, val)| {
                    let next = if DENY.iter().any(|d| k.eq_ignore_ascii_case(d)) {
                        Value::String("[redacted]".into())
                    } else {
                        redact_value(val)
                    };
                    (k.clone(), next)
                })
                .collect(),
        ),
        Value::Array(arr) => {
            let mut items: Vec<Value> = arr.iter().take(MAX_ARRAY).map(redact_value).collect();
            if arr.len() > MAX_ARRAY {
                items.push(json!({ "_truncated": arr.len() - MAX_ARRAY }));
            }
            Value::Array(items)
        }
        Value::String(s) if s.len() > MAX_STRING => Value::String(format!(
            "{}…[+{} chars]",
            &s[..MAX_STRING],
            s.len() - MAX_STRING
        )),
        other => other.clone(),
    }
}

fn build_span(
    name: &str,
    trace_id: &str,
    span_id: &str,
    parent_span_id: Option<&str>,
    start_ns: u64,
    end_ns: u64,
    attrs: &SpanAttrs,
) -> Value {
    let mut attributes = vec![
        otel_str("langfuse.observation.type", "span"),
        otel_str("langfuse.trace.name", name),
    ];
    let mut push_pair = |lf_key: &str, key: &str, val: &str| {
        attributes.push(otel_str(lf_key, val));
        attributes.push(otel_str(key, val));
    };
    if let Some(uid) = &attrs.user_id {
        push_pair("langfuse.user.id", "user.id", uid);
    }
    if let Some(sid) = &attrs.session_id {
        push_pair("langfuse.session.id", "session.id", sid);
    }
    if let Some(obj) = attrs.metadata.as_object() {
        for (k, v) in obj {
            let s = v
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| v.to_string());
            push_pair(&format!("langfuse.trace.metadata.{k}"), k, &s);
        }
    }
    if let Some(input) = attrs.input.as_ref().map(redact_value) {
        push_pair("langfuse.observation.input", "input", &input.to_string());
    }
    if let Some(output) = attrs.output.as_ref().map(redact_value) {
        push_pair("langfuse.observation.output", "output", &output.to_string());
    }
    for tag in &attrs.tags {
        attributes.push(otel_str("langfuse.trace.tags", tag));
    }
    if let Some(msg) = &attrs.status_message {
        attributes.push(otel_str("langfuse.observation.status_message", msg));
    }

    let mut status = json!({ "code": if attrs.level == Some("ERROR") { 2 } else { 1 } });
    if let Some(msg) = &attrs.status_message {
        status["message"] = json!(msg);
    }
    let mut span = json!({
        "traceId": trace_id,
        "spanId": span_id,
        "name": name,
        "kind": 1,
        "startTimeUnixNano": start_ns.to_string(),
        "endTimeUnixNano": end_ns.to_string(),
        "attributes": attributes,
        "status": status,
    });
    if let Some(parent) = parent_span_id {
        span["parentSpanId"] = json!(parent);
    }
    span
}

async fn trace_span<F, Fut, T, P>(
    client: Arc<Langfuse>,
    name: &str,
    trace_id: String,
    parent_span_id: Option<String>,
    attrs: SpanAttrs,
    f: F,
    should_export: P,
) -> T
where
    F: FnOnce(SpanSink) -> Fut,
    Fut: Future<Output = T>,
    P: FnOnce(&T) -> bool,
{
    let span_id = new_span_id();
    let start_ns = now_nanos();
    let inner = Arc::new(Mutex::new(attrs));
    let sink = SpanSink(Some(inner.clone()));
    let ctx = SpanCtx {
        trace_id: trace_id.clone(),
        span_id: span_id.clone(),
    };
    let result = SPAN_CTX.scope(ctx, f(sink)).await;
    let end_ns = now_nanos();
    if should_export(&result) {
        let attrs = inner
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default();
        let span = build_span(
            name,
            &trace_id,
            &span_id,
            parent_span_id.as_deref(),
            start_ns,
            end_ns,
            &attrs,
        );
        client.export_fire_and_forget(vec![span]);
    }
    result
}

/// Run `f` as the root trace + span (e.g. `a2a.message_send`).
pub async fn observe_root<F, Fut, T>(name: &str, attrs: SpanAttrs, f: F) -> T
where
    F: FnOnce(SpanSink) -> Fut,
    Fut: Future<Output = T>,
{
    observe_root_if(name, attrs, f, |_| true).await
}

/// Run `f` as a root trace, exporting it only when `should_export` accepts its result.
pub async fn observe_root_if<F, Fut, T, P>(
    name: &str,
    attrs: SpanAttrs,
    f: F,
    should_export: P,
) -> T
where
    F: FnOnce(SpanSink) -> Fut,
    Fut: Future<Output = T>,
    P: FnOnce(&T) -> bool,
{
    match Langfuse::global() {
        Some(client) => {
            trace_span(client, name, new_trace_id(), None, attrs, f, should_export).await
        }
        None => f(SpanSink(None)).await,
    }
}

/// Nested span under the current root (no-op when Langfuse off or no parent).
pub async fn observe_child<F, Fut, T>(name: &str, attrs: SpanAttrs, f: F) -> T
where
    F: FnOnce(SpanSink) -> Fut,
    Fut: Future<Output = T>,
{
    let Some(client) = Langfuse::global() else {
        return f(SpanSink(None)).await;
    };
    let Ok(parent) = SPAN_CTX.try_with(|c| c.clone()) else {
        return f(SpanSink(None)).await;
    };
    trace_span(
        client,
        name,
        parent.trace_id,
        Some(parent.span_id),
        attrs,
        f,
        |_| true,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_secrets() {
        let v = json!({"skill":"x","auth_secret":"boom","nested":{"api_key":"k"}});
        let r = redact_value(&v);
        assert_eq!(r["auth_secret"], "[redacted]");
        assert_eq!(r["nested"]["api_key"], "[redacted]");
        assert_eq!(r["skill"], "x");
    }

    #[test]
    fn ids_are_hex_widths() {
        assert_eq!(new_trace_id().len(), 32);
        assert_eq!(new_span_id().len(), 16);
    }

    #[test]
    fn build_span_shape() {
        let attrs = SpanAttrs {
            metadata: json!({"skill": "probe"}),
            tags: vec!["coop".into()],
            user_id: Some("agent-1".into()),
            ..Default::default()
        };
        let s = build_span(
            "a2a.message_send",
            &new_trace_id(),
            &new_span_id(),
            None,
            1,
            2,
            &attrs,
        );
        assert_eq!(s["name"], "a2a.message_send");
        assert!(s["attributes"].as_array().unwrap().len() >= 3);
    }
}
