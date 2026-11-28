use coop_domain::{intersect_scopes, IdentityProof, Principal, Role, Scope, TrustScore};
use coop_identity::ApiKeyDirectory;
use http::header::{HeaderMap, HeaderValue, AUTHORIZATION};

#[test]
fn operator_can_invoke() {
    let dir = ApiKeyDirectory::demo();
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Bearer nego-a-demo-key"),
    );
    let p = dir.authenticate(&headers).unwrap();
    p.authorize("supplier.read").unwrap();
    p.authorize("negotiate").unwrap();
    p.authorize("peer.message").unwrap();
}

#[test]
fn authenticate_and_authorize_helper() {
    let dir = ApiKeyDirectory::demo();
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Bearer nego-a-demo-key"),
    );
    let (p, trust) = dir
        .authenticate_and_authorize(&headers, "negotiate")
        .unwrap();
    assert_eq!(p.agent_id, "negotiation-a");
    assert_eq!(trust, TrustScore::Medium);
}

#[test]
fn reader_only_read() {
    let p = Principal {
        agent_id: "r".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert!(p.authorize("supplier.read").is_ok());
    assert!(p.authorize("negotiate").is_err());
}

#[test]
fn admin_not_act() {
    let p = Principal {
        agent_id: "a".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Admin],
    };
    assert!(p.can_invoke(Scope::AuditRead));
    assert!(!p.can_invoke(Scope::TaskExecute));
    assert!(p.authorize("negotiate").is_err());
}

#[test]
fn skill_convention() {
    assert_eq!(
        Scope::required_for_skill("x.read").unwrap(),
        Scope::TaskRead
    );
    assert_eq!(
        Scope::required_for_skill("x.consult").unwrap(),
        Scope::AgentConsult
    );
    assert_eq!(
        Scope::required_for_skill("peer.message").unwrap(),
        Scope::ToolInvoke
    );
    assert_eq!(
        Scope::required_for_skill("negotiate").unwrap(),
        Scope::TaskExecute
    );
}

#[test]
fn intersect() {
    assert_eq!(
        intersect_scopes(
            &[Scope::TaskRead, Scope::TaskExecute],
            &[Scope::TaskExecute]
        ),
        vec![Scope::TaskExecute]
    );
}

#[test]
fn trust_reader() {
    let p = Principal {
        agent_id: "r".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert_eq!(p.trust_score(IdentityProof::SharedSecret), TrustScore::Low);
}
