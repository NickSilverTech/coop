use coop_domain::{Principal, Role, Scope, TrustScore};
use coop_identity::ApiKeyDirectory;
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
    let dir = ApiKeyDirectory::demo();
    dir.authenticate_and_authorize(&bearer("nego-a-demo-key"), "negotiate")
        .unwrap();
    dir.authenticate_and_authorize(&bearer("nego-a-demo-key"), "supplier.read")
        .unwrap();

    let reader = Principal {
        agent_id: "r".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert!(reader.authorize("supplier.read").is_ok());
    assert!(reader.authorize("negotiate").is_err());

    let admin = Principal {
        agent_id: "a".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Admin],
    };
    assert!(admin.authorize("negotiate").is_err());
    assert!(Role::Admin.grants(Scope::AuditRead));
    assert!(!Role::Admin.grants(Scope::TaskExecute));
}

#[test]
fn skill_convention() {
    assert_eq!(Scope::for_skill("x.read").unwrap(), Scope::TaskRead);
    assert_eq!(Scope::for_skill("x.consult").unwrap(), Scope::AgentConsult);
    assert_eq!(Scope::for_skill("peer.message").unwrap(), Scope::ToolInvoke);
    assert_eq!(Scope::for_skill("negotiate").unwrap(), Scope::TaskExecute);
}

#[test]
fn trust_bands() {
    let reader = Principal {
        agent_id: "r".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert_eq!(
        reader.trust_score(coop_domain::IdentityProof::SharedSecret),
        TrustScore::Low
    );
}
