use coop_domain::{IdentityProof, Principal, Role, Scope, TrustScore};
use coop_identity::{ApiKeyDirectory, IdentityAuth};
use http::header::{HeaderMap, HeaderValue, AUTHORIZATION};

fn bearer(key: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(
        AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {key}")).unwrap(),
    );
    h
}

#[test]
fn operator_ok_reader_denied_admin_not_act() {
    let auth = IdentityAuth::new(ApiKeyDirectory::demo(), None, None);
    auth.authenticate_and_authorize(&bearer("agent-a-demo-key"), "task.execute")
        .unwrap();
    auth.authenticate_and_authorize(&bearer("agent-a-demo-key"), "task.read")
        .unwrap();

    let reader = Principal {
        agent_id: "r".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert!(reader.authorize("task.read").is_ok());
    assert!(reader.authorize("task.execute").is_err());

    let admin = Principal {
        agent_id: "a".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Admin],
    };
    assert!(admin.authorize("task.execute").is_err());
    assert!(Role::Admin.grants(Scope::AuditRead));
    assert!(!Role::Admin.grants(Scope::TaskExecute));
}

#[test]
fn skill_convention() {
    assert_eq!(Scope::for_skill("task.read").unwrap(), Scope::TaskRead);
    assert_eq!(
        Scope::for_skill("agent.consult").unwrap(),
        Scope::AgentConsult
    );
    assert_eq!(Scope::for_skill("peer.message").unwrap(), Scope::ToolInvoke);
    assert_eq!(
        Scope::for_skill("task.execute").unwrap(),
        Scope::TaskExecute
    );
}

#[test]
fn trust_bands() {
    let reader = Principal {
        agent_id: "r".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert_eq!(
        reader.trust_score(IdentityProof::SharedSecret),
        TrustScore::Low
    );
}
