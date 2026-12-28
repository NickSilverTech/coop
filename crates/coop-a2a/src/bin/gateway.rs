//! Coop auth hub — thin HTTP router over Identity / Registry / Routing handlers.

use anyhow::Result;
use axum::extract::{MatchedPath, Request};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::Router;
use clap::Parser;
use coop_a2a::agent_backend::{connect_backends, mcp_bindings_from_registry};
use coop_a2a::http::{
    a2a_rpc, agent_card, connect_agent, create_fleet, create_principal, delete_fleet_member,
    get_fleet, get_principal, health, list_fleets, mint_api_credential, patch_fleet,
    patch_principal, put_fleet_member, ready, revoke_api_credential, whoami, AppState,
};
use coop_a2a::http::{fleet_signal, fleet_start, fleet_status};
use coop_a2a::hub::HubService;
use coop_a2a::observability::{observe_root_if, SpanAttrs};
use coop_store::bootstrap;
use coop_temporal::TemporalConfig;
use serde_json::json;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;

fn is_authorization_denial(status: StatusCode) -> bool {
    matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

async fn trace_authorization_denials(request: Request, next: Next) -> Response {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(MatchedPath::as_str)
        .unwrap_or("unmatched");
    let attrs = SpanAttrs {
        metadata: json!({
            "http.method": request.method().as_str(),
            "http.route": route,
        }),
        tags: vec!["authorization".into()],
        ..Default::default()
    };
    observe_root_if(
        "http.authorization_denied",
        attrs,
        |sink| async move {
            let response = next.run(request).await;
            let status = response.status();
            let denied = is_authorization_denial(status);
            if denied {
                sink.merge_metadata(json!({"http.status_code": status.as_u16()}));
                sink.set_error(format!("HTTP {status} authorization denied"));
                sink.set_output(json!({
                    "status": status.as_u16(),
                    "outcome": "denied",
                }));
            }
            (response, denied)
        },
        |(_, denied)| *denied,
    )
    .await
    .0
}

#[derive(Parser, Debug)]
struct Args {
    /// Listen address. Cloud Run sets `PORT` — when unset, defaults to local `127.0.0.1:7090`.
    #[arg(long, default_value_t = default_listen_addr())]
    addr: SocketAddr,

    /// Worldwide Agentic Web static publish root (manifest, network, browser runtime).
    /// Defaults to `COOP_WAW_ROOT`, then `./static` next to the process cwd.
    #[arg(long, env = "COOP_WAW_ROOT")]
    waw_root: Option<PathBuf>,
}

fn resolve_waw_root(explicit: Option<PathBuf>) -> Option<PathBuf> {
    let candidates = [
        explicit,
        std::env::var_os("COOP_WAW_ROOT").map(PathBuf::from),
        Some(PathBuf::from("static")),
        Some(PathBuf::from("crates/coop-a2a/static")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|p| p.join("agent-manifest.json").is_file())
}

fn default_listen_addr() -> SocketAddr {
    if let Ok(port) = std::env::var("PORT") {
        format!("0.0.0.0:{port}")
            .parse()
            .unwrap_or_else(|_| "0.0.0.0:8080".parse().expect("addr"))
    } else {
        "127.0.0.1:7090".parse().expect("addr")
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    let args = Args::parse();
    tracing::info!(%args.addr, "starting coop-gateway");
    let boot = bootstrap().await?;
    let agents = connect_backends(&boot.registry).await?;
    let auth = Arc::new(boot.auth);
    let mut mcp = mcp_bindings_from_registry(&boot.registry);
    for binding in &mut mcp {
        (binding.fleet_id, binding.for_agent) = boot.store.get_mcp_scope(&binding.id).await?;
    }
    let fleets = Arc::new(RwLock::new(boot.registry.fleets.clone()));
    let hub = HubService::new(auth.clone(), agents, fleets.clone()).with_store(boot.store.clone());
    let state = AppState {
        public_url: format!("http://{}", args.addr),
        hub,
        auth,
        mcp: Arc::new(RwLock::new(mcp)),
        store: Some(boot.store),
        connect_lock: Arc::new(tokio::sync::Mutex::new(())),
        temporal: TemporalConfig::from_env(),
    };

    let api = Router::new()
        .route("/.well-known/agent.json", get(agent_card))
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/whoami", get(whoami))
        .route("/identity/principals", post(create_principal))
        .route(
            "/identity/principals/{id}",
            get(get_principal).patch(patch_principal),
        )
        .route(
            "/identity/principals/{id}/credentials/api",
            post(mint_api_credential),
        )
        .route(
            "/identity/credentials/api/{hash}/revoke",
            post(revoke_api_credential),
        )
        .route("/fleets", get(list_fleets).post(create_fleet))
        .route("/fleets/{id}", get(get_fleet).patch(patch_fleet))
        .route(
            "/fleets/{id}/members/{agent}",
            put(put_fleet_member).delete(delete_fleet_member),
        )
        .route("/fleets/{id}/runs", post(fleet_start))
        .route("/fleets/{id}/runs/{workflow_id}/signal", post(fleet_signal))
        .route("/fleets/{id}/runs/{workflow_id}", get(fleet_status))
        .route("/agents/connect", post(connect_agent))
        .route("/a2a", post(a2a_rpc))
        .with_state(state)
        .layer(middleware::from_fn(trace_authorization_denials));

    // WAW MVP: same origin serves portable network + browser runtime + hub API.
    let app = if let Some(root) = resolve_waw_root(args.waw_root.clone()) {
        tracing::info!(path = %root.display(), "serving WAW static publish");
        let index = root.join("index.html");
        api.route_service("/coop_hub", ServeFile::new(index.clone()))
            .fallback_service(ServeDir::new(root).append_index_html_on_directories(true))
            .layer(CorsLayer::permissive())
    } else {
        tracing::warn!("WAW static root not found (set COOP_WAW_ROOT); API-only mode");
        api.layer(CorsLayer::permissive())
    };

    tracing::info!("coop auth hub on http://{}", args.addr);
    axum::serve(tokio::net::TcpListener::bind(args.addr).await?, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_denial_tracing_only_selects_401_and_403() {
        assert!(is_authorization_denial(StatusCode::UNAUTHORIZED));
        assert!(is_authorization_denial(StatusCode::FORBIDDEN));
        assert!(!is_authorization_denial(StatusCode::BAD_REQUEST));
        assert!(!is_authorization_denial(StatusCode::INTERNAL_SERVER_ERROR));
    }
}
