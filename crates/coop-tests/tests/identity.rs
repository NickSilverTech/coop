//! Identity AuthN + domain RBAC AuthZ + trust score.

use coop_domain::{
    intersect_scopes, IdentityProof, Principal, Role, Scope, ScopePreset, TrustScore,
};
use coop_identity::ApiKeyDirectory;
use http::header::{HeaderMap, HeaderValue, AUTHORIZATION};

#[test]
fn bearer_auth_and_skill_scope() {
    let dir = ApiKeyDirectory::demo();
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Bearer nego-a-demo-key"),
    );
    let p = dir.authenticate(&headers).unwrap();
    assert_eq!(p.agent_id, "negotiation-a");
    assert_eq!(p.roles, vec![Role::Operator]);
    p.authorize("negotiate").unwrap();
    p.authorize("supplier.read").unwrap();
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
fn trust_score_from_identity() {
    let reader = Principal {
        agent_id: "r".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert_eq!(
        reader.trust_score(IdentityProof::SharedSecret),
        TrustScore::Low
    );
    assert!(reader
        .authorize_with_trust("negotiate", IdentityProof::SharedSecret)
        .is_err());
    assert!(reader
        .authorize_with_trust("supplier.read", IdentityProof::SharedSecret)
        .is_ok());

    let admin = Principal {
        agent_id: "a".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Admin],
    };
    assert_eq!(
        admin.trust_score(IdentityProof::SharedSecret),
        TrustScore::High
    );
    assert_eq!(admin.trust_score(IdentityProof::Mtls), TrustScore::High);
}

#[test]
fn reader_cannot_act() {
    let p = Principal {
        agent_id: "low".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Reader],
    };
    assert!(!p.can_invoke(Scope::TaskExecute));
    assert!(p.can_invoke(Scope::TaskRead));
    assert!(p.authorize("negotiate").is_err());
    assert!(p.authorize("supplier.read").is_ok());
}

#[test]
fn operator_can_communicate_admin_cannot() {
    let op = Principal {
        agent_id: "op".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Operator],
    };
    // Current hub path: message/send + skill (negotiate / peer.message).
    assert!(op.can_invoke(Scope::TaskExecute));
    assert!(op.can_invoke(Scope::MessageSend));
    op.authorize("negotiate").unwrap();
    op.authorize("peer.message").unwrap();

    let admin = Principal {
        agent_id: "hi".into(),
        tenant_id: "t".into(),
        roles: vec![Role::Admin],
    };
    // Admin preset ≠ Act — registry/audit only, not agent communication.
    assert!(!admin.can_invoke(Scope::TaskExecute));
    assert!(!admin.can_invoke(Scope::MessageSend));
    assert!(admin.authorize("negotiate").is_err());
    assert!(admin.authorize("peer.message").is_err());
    assert!(admin.can_invoke(Scope::AuditRead));
    assert!(admin.can_invoke(Scope::AgentRegister));
    admin.authorize("audit.read").unwrap();
}

#[test]
fn demo_keys_match_communication() {
    let dir = ApiKeyDirectory::demo();
    let mut headers = HeaderMap::new();
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("Bearer nego-b-demo-key"),
    );
    let (p, _) = dir
        .authenticate_and_authorize(&headers, "negotiate")
        .unwrap();
    assert_eq!(p.agent_id, "negotiation-b");
    p.authorize("peer.message").unwrap();
}

#[test]
fn role_presets_are_independent() {
    assert!(ScopePreset::Admin.scopes().contains(&Scope::AuditRead));
    assert!(!ScopePreset::Admin.scopes().contains(&Scope::TaskExecute));
    assert!(Role::Operator.grants(Scope::TaskExecute));
    assert!(!Role::Admin.grants(Scope::TaskExecute));
    assert!(Role::Service.grants(Scope::TaskExecute));
    assert!(Role::Service.grants(Scope::PolicyWrite));
}

#[test]
fn skill_maps_to_fine_grained_scope() {
    assert_eq!(
        Scope::required_for_skill("supplier.read").unwrap(),
        Scope::TaskRead
    );
    assert_eq!(
        Scope::required_for_skill("negotiate").unwrap(),
        Scope::TaskExecute
    );
    assert_eq!(
        Scope::required_for_skill("investigate").unwrap(),
        Scope::TaskExecute
    );
    assert_eq!(
        Scope::required_for_skill("foo.consult").unwrap(),
        Scope::AgentConsult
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
        serde_json::to_string(&Scope::TaskExecute).unwrap(),
        "\"task:execute\""
    );
}

#[test]
fn delegation_attenuates_scopes() {
    let user = [Scope::TaskRead, Scope::TaskExecute, Scope::AuditRead];
    let agent = [Scope::TaskRead, Scope::TaskExecute, Scope::ToolInvoke];
    let delegated = [Scope::TaskExecute, Scope::SecretsRead];
    let effective = intersect_scopes(&intersect_scopes(&user, &agent), &delegated);
    assert_eq!(effective, vec![Scope::TaskExecute]);
}
