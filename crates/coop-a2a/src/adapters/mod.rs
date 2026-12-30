//! Upstream agent adapters (`lindle`, `mas`, `mcp`, `peer`) & shared HTTP transport.

use crate::models::JsonRpcResponse;
use crate::observability::{observe_child, SpanAttrs, SpanSink};
use anyhow::{bail, Result};
use coop_registry::AgentBackendConfig;
use serde_json::{json, Value};
use std::future::Future;

pub mod client;
pub mod http_base;
pub mod lindle;
pub mod mas;
pub mod mcp;
pub mod peer;

/// Shared Template Method for `AgentBackend::dispatch_skill`:
/// validates skill support, builds tracing attributes, runs the adapter closure,
/// and records errors on the span sink.
pub(super) async fn dispatch_observed<F, Fut>(
    cfg: &AgentBackendConfig,
    kind: &'static str,
    span_name: &'static str,
    skill: &str,
    input: Value,
    run: F,
) -> Result<JsonRpcResponse>
where
    F: FnOnce(SpanSink) -> Fut,
    Fut: Future<Output = Result<JsonRpcResponse>>,
{
    if !cfg.supports(skill) {
        bail!("agent `{}` does not support skill `{skill}`", cfg.id);
    }
    let attrs = SpanAttrs {
        metadata: json!({
            "backend.kind": kind,
            "agent_id": cfg.id,
            "skill": skill,
        }),
        input: Some(input),
        tags: vec![kind.into()],
        ..Default::default()
    };
    observe_child(span_name, attrs, |sink| async move {
        match run(sink.clone()).await {
            Ok(resp) => Ok(resp),
            Err(e) => {
                sink.set_error(e.to_string());
                Err(e)
            }
        }
    })
    .await
}
