//! Hub agent registry config.

use coop_application::{AgentBackendConfig, AgentBackendKind, AuthStyle, OrchestratorConfig};

fn agents_http() -> AgentBackendConfig {
    AgentBackendConfig {
        id: "agents-http".into(),
        kind: AgentBackendKind::AgentsHttp,
        base_url: "http://127.0.0.1:8080".into(),
        auth_secret: "hunter2-do-not-leak".into(),
        auth_style: AuthStyle::BearerAndLindleHeader,
        health_path: "/health".into(),
        default_tenant_id: "t".into(),
        skills: vec!["task.execute".into(), "task.read".into()],
        priority: 10,
        required: true,
    }
}

fn mcp() -> AgentBackendConfig {
    AgentBackendConfig {
        id: "mcp".into(),
        kind: AgentBackendKind::Mcp,
        base_url: "http://127.0.0.1:8000/mcp".into(),
        auth_secret: "mcp-secret".into(),
        auth_style: AuthStyle::McpSecret,
        health_path: "/mcp".into(),
        default_tenant_id: "t".into(),
        skills: vec!["task.read".into()],
        priority: 0,
        required: false,
    }
}

fn peer_a() -> AgentBackendConfig {
    AgentBackendConfig {
        id: "agent-a".into(),
        kind: AgentBackendKind::A2aPeer,
        base_url: "http://127.0.0.1:7091".into(),
        auth_secret: "peer-secret".into(),
        auth_style: AuthStyle::Bearer,
        health_path: "/.well-known/agent.json".into(),
        default_tenant_id: "shared".into(),
        skills: vec!["peer.message".into()],
        priority: 50,
        required: false,
    }
}

#[test]
fn mcp_preferred_for_task_read() {
    let mut orch = OrchestratorConfig::default();
    orch.push(agents_http());
    orch.push(mcp());
    assert_eq!(
        orch.backend_for_skill("task.read").unwrap().kind,
        AgentBackendKind::Mcp
    );
}

#[test]
fn task_execute_uses_agents_http() {
    let mut orch = OrchestratorConfig::default();
    orch.push(agents_http());
    orch.push(mcp());
    assert_eq!(
        orch.backend_for_skill("task.execute").unwrap().kind,
        AgentBackendKind::AgentsHttp
    );
}

#[test]
fn peer_by_id() {
    let mut orch = OrchestratorConfig::default();
    orch.push(agents_http());
    orch.push(peer_a());
    assert_eq!(
        orch.by_id("agent-a").unwrap().kind,
        AgentBackendKind::A2aPeer
    );
}

#[test]
fn secret_redacted_in_debug() {
    let dbg = format!("{:?}", agents_http());
    assert!(dbg.contains("***"));
    assert!(!dbg.contains("hunter2-do-not-leak"));
}
