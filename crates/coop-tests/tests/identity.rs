//! Identity AuthN + domain RBAC AuthZ + trust score — live skills only.

use coop_domain::{
    intersect_scopes, IdentityProof, Principal, Role, Scope, ScopePreset, TrustScore,
};
use coop_identity::ApiKeyDirectory;
use http::header::{HeaderMap, HeaderValue, AUTHORIZATION};

#[test]
fn bearer_auth_and_live_skills() {
    let dir = ApiKeyDirectory::demo();
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Bearer nego-a-demo-key"),
    );
    let p = dir.authenticate(&headers).unwrap();
    assert_eq!(p.roles, vec![Role::Operator]);
    p.authorize("supplier.read").unwrap();
    p.authorize("investigate").unwrap();
    p.authorize("negotiate").unwrap();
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
fn reader_only_supplier_read() {
    let p = Principal {
        agent_id: "low".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert!(p.authorize("supplier.read").is_ok());
    assert!(p.authorize("investigate").is_err());
    assert!(p.authorize("negotiate").is_err());
    assert!(p
        .authorize_with_trust("supplier.read", IdentityProof::SharedSecret)
        .is_ok());
}

#[test]
fn contributor_can_investigate_not_negotiate() {
    let p = Principal {
        agent_id: "c".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Contributor],
    };
    p.authorize("supplier.read").unwrap();
    p.authorize("investigate").unwrap();
    assert!(p.authorize("negotiate").is_err());
    assert!(p.authorize("peer.message").is_err());
}

#[test]
fn operator_runs_all_live_skills() {
    let p = Principal {
        agent_id: "op".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Operator],
    };
    p.authorize("supplier.read").unwrap();
    p.authorize("investigate").unwrap();
    p.authorize("negotiate").unwrap();
    p.authorize("peer.message").unwrap();
}

#[test]
fn admin_alone_cannot_call_live_skills() {
    let p = Principal {
        agent_id: "hi".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Admin],
    };
    assert!(ScopePreset::Admin.scopes().is_empty());
    assert!(p.authorize("negotiate").is_err());
    assert!(p.authorize("supplier.read").is_err());
    assert_eq!(p.trust_score(IdentityProof::SharedSecret), TrustScore::High);
}

#[test]
fn live_skill_scope_map() {
    assert_eq!(
        Scope::required_for_skill("supplier.read").unwrap(),
        Scope::TaskRead
    );
    assert_eq!(
        Scope::required_for_skill("investigate").unwrap(),
        Scope::AgentConsult
    );
    assert_eq!(
        Scope::required_for_skill("negotiate").unwrap(),
        Scope::TaskExecute
    );
    assert_eq!(
        Scope::required_for_skill("peer.message").unwrap(),
        Scope::MessageSend
    );
    assert!(Scope::required_for_skill("totally.unknown").is_err());
}

#[test]
fn scope_serde_resource_verb() {
    assert_eq!(
        serde_json::to_string(&Scope::TaskRead).unwrap(),
        "\"task:read\""
    );
    assert_eq!(
        serde_json::to_string(&Scope::AgentConsult).unwrap(),
        "\"agent:consult\""
    );
    assert_eq!(
        serde_json::to_string(&Scope::TaskExecute).unwrap(),
        "\"task:execute\""
    );
    assert_eq!(
        serde_json::to_string(&Scope::MessageSend).unwrap(),
        "\"message:send\""
    );
}

#[test]
fn demo_operator_keys_can_negotiate() {
    let dir = ApiKeyDirectory::demo();
    for key in ["nego-a-demo-key", "nego-b-demo-key"] {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {key}")).unwrap(),
        );
        dir.authenticate_and_authorize(&headers, "negotiate")
            .unwrap();
    }
}

#[test]
fn delegation_attenuates_scopes() {
    let user = [Scope::TaskRead, Scope::TaskExecute];
    let agent = [Scope::TaskRead, Scope::TaskExecute, Scope::MessageSend];
    let delegated = [Scope::TaskExecute];
    let effective = intersect_scopes(&intersect_scopes(&user, &agent), &delegated);
    assert_eq!(effective, vec![Scope::TaskExecute]);
}
