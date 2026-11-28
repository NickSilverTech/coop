//! Hub AuthZ: free-form skills → A2A scopes (any AgentBackend), not Lindle names.

use coop_domain::{
    intersect_scopes, IdentityProof, Principal, Role, Scope, ScopePreset, TrustScore,
};
use coop_identity::ApiKeyDirectory;
use http::header::{HeaderMap, HeaderValue, AUTHORIZATION};

#[test]
fn operator_can_invoke_adapter_skills() {
    let dir = ApiKeyDirectory::demo();
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Bearer nego-a-demo-key"),
    );
    let p = dir.authenticate(&headers).unwrap();
    p.authorize("supplier.read").unwrap();
    p.authorize("negotiate").unwrap();
    p.authorize("investigate").unwrap();
    p.authorize("other-agent.do-work").unwrap();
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
fn reader_only_star_read() {
    let p = Principal {
        agent_id: "low".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert!(p.authorize("supplier.read").is_ok());
    assert!(p.authorize("metrics.read").is_ok());
    assert!(p.authorize("negotiate").is_err());
    assert!(p.authorize("peer.message").is_err());
}

#[test]
fn contributor_star_consult() {
    let p = Principal {
        agent_id: "c".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Contributor],
    };
    p.authorize("supplier.read").unwrap();
    p.authorize("risk.consult").unwrap();
    assert!(p.authorize("negotiate").is_err());
}

#[test]
fn admin_alone_cannot_message_send() {
    let p = Principal {
        agent_id: "hi".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Admin],
    };
    assert!(ScopePreset::Admin.scopes().is_empty());
    assert!(p.authorize("negotiate").is_err());
    assert!(p.authorize("peer.message").is_err());
    assert_eq!(p.trust_score(IdentityProof::SharedSecret), TrustScore::High);
}

#[test]
fn skill_convention_not_lindle_whitelist() {
    assert_eq!(
        Scope::required_for_skill("anything.read").unwrap(),
        Scope::TaskRead
    );
    assert_eq!(
        Scope::required_for_skill("foo.consult").unwrap(),
        Scope::AgentConsult
    );
    assert_eq!(
        Scope::required_for_skill("peer.message").unwrap(),
        Scope::MessageSend
    );
    assert_eq!(
        Scope::required_for_skill("negotiate").unwrap(),
        Scope::TaskExecute
    );
    assert_eq!(
        Scope::required_for_skill("custom-agent.run").unwrap(),
        Scope::TaskExecute
    );
    assert!(Scope::required_for_skill("").is_err());
}

#[test]
fn scope_serde() {
    assert_eq!(
        serde_json::to_string(&Scope::MessageSend).unwrap(),
        "\"message:send\""
    );
}

#[test]
fn demo_operators_can_talk() {
    let dir = ApiKeyDirectory::demo();
    for key in ["nego-a-demo-key", "nego-b-demo-key"] {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {key}")).unwrap(),
        );
        dir.authenticate_and_authorize(&headers, "peer.message")
            .unwrap();
    }
}

#[test]
fn delegation_attenuates() {
    let user = [Scope::TaskRead, Scope::TaskExecute];
    let agent = [Scope::TaskExecute, Scope::MessageSend];
    assert_eq!(intersect_scopes(&user, &agent), vec![Scope::TaskExecute]);
}
