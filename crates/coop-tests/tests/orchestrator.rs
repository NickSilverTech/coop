//! Generic AgentBackendConfig routing by skill.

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

#[test]
fn mcp_preferred_for_task_read() {
    let mut orch = OrchestratorConfig::default();
    orch.push(agents_http());
    orch.push(mcp());
    let chosen = orch.backend_for_skill("task.read").unwrap();
    assert_eq!(chosen.kind, AgentBackendKind::Mcp);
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
fn secret_redacted_in_debug() {
    let dbg = format!("{:?}", agents_http());
    assert!(dbg.contains("***"));
    assert!(!dbg.contains("hunter2-do-not-leak"));
}
