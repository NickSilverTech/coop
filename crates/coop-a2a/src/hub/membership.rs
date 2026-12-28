//! Fleet membership and tenant-alignment policy (Routing BC domain rules).

use super::{dev_open_fleets, AuthContext, HubError};
use crate::auth_audit::audit_decision;
use crate::models::JsonRpcRequest;
use axum::http::StatusCode;
use coop_domain::{AssuranceLevel, AuthorizationDecision, DenialReason, Fleet, Principal};

pub(super) fn check_fleet_member_locked(
    fleets: &[Fleet],
    principal: &Principal,
    fleet_id: &str,
    assurance: AssuranceLevel,
) -> Result<AuthorizationDecision, HubError> {
    let mapped = principal.mapped_agent_id().map(str::to_string);
    if fleets.is_empty() {
        return if dev_open_fleets() {
            Ok(membership_allow(principal, mapped, assurance, None))
        } else {
            Err(membership_deny(
                principal,
                mapped,
                assurance,
                DenialReason::FleetNotFound,
                None,
            ))
        };
    }
    let Some(fleet) = fleets.iter().find(|f| f.id == fleet_id) else {
        return Err(membership_deny(
            principal,
            mapped,
            assurance,
            DenialReason::FleetNotFound,
            Some((fleet_id, None)),
        ));
    };
    if !fleet.is_active() {
        return Err(membership_deny(
            principal,
            mapped,
            assurance,
            DenialReason::FleetSuspended,
            Some((&fleet.id, Some(fleet.revision))),
        ));
    }
    // Scoped Service / global Admin may seed an empty fleet (POST /fleets -> connect).
    if principal.has_fleet_scope(&fleet.id) {
        return Ok(membership_allow(principal, mapped, assurance, Some(fleet)));
    }
    if fleet.is_empty_roster() {
        return Err(membership_deny(
            principal,
            mapped,
            assurance,
            DenialReason::NotFleetMember,
            Some((&fleet.id, Some(fleet.revision))),
        ));
    }
    let Some(caller) = principal.mapped_agent_id() else {
        return Err(membership_deny(
            principal,
            None,
            assurance,
            DenialReason::IdentityMappingMissing,
            Some((&fleet.id, Some(fleet.revision))),
        ));
    };
    if fleet.contains_active(caller) {
        return Ok(membership_allow(
            principal,
            Some(caller.into()),
            assurance,
            Some(fleet),
        ));
    }
    Err(membership_deny(
        principal,
        Some(caller.into()),
        assurance,
        DenialReason::NotFleetMember,
        Some((&fleet.id, Some(fleet.revision))),
    ))
}

/// Operator must share a fleet with the target; Admin/scoped Service use `has_fleet_scope`.
/// Fail closed: empty roster / missing fleets deny unless `COOP_DEV_OPEN_FLEETS=1`.
pub(super) fn ensure_fleet_membership_locked(
    fleets: &[Fleet],
    principal: &Principal,
    target_id: &str,
    assurance: AssuranceLevel,
) -> Result<AuthorizationDecision, HubError> {
    let mapped = principal.mapped_agent_id().map(str::to_string);
    if fleets.is_empty() {
        return if dev_open_fleets() {
            Ok(membership_allow(principal, mapped, assurance, None))
        } else {
            Err(membership_deny(
                principal,
                mapped,
                assurance,
                DenialReason::FleetNotFound,
                None,
            ))
        };
    }

    if let Some(fleet) = fleets.iter().find(|f| {
        f.is_active()
            && !f.is_empty_roster()
            && principal.has_fleet_scope(&f.id)
            && f.contains_active(target_id)
    }) {
        return Ok(membership_allow(principal, mapped, assurance, Some(fleet)));
    }

    let Some(caller) = principal.mapped_agent_id() else {
        return Err(membership_deny(
            principal,
            None,
            assurance,
            DenialReason::IdentityMappingMissing,
            None,
        ));
    };

    if let Some(fleet) = fleets.iter().find(|f| {
        f.is_active()
            && !f.is_empty_roster()
            && f.contains_active(caller)
            && f.contains_active(target_id)
    }) {
        return Ok(membership_allow(
            principal,
            Some(caller.into()),
            assurance,
            Some(fleet),
        ));
    }

    let reason = if fleets.iter().any(|f| {
        f.is_active()
            && (f.get(caller).is_some_and(|m| !m.is_active())
                || f.get(target_id).is_some_and(|m| !m.is_active()))
    }) {
        DenialReason::NotFleetMember
    } else if fleets
        .iter()
        .any(|f| f.contains(target_id) && !f.is_active())
    {
        DenialReason::FleetSuspended
    } else {
        DenialReason::NotFleetMember
    };
    Err(membership_deny(
        principal,
        Some(caller.into()),
        assurance,
        reason,
        None,
    ))
}

/// When principal is bound to a real tenant (not `shared`/empty), message `tenant_id` must match.
pub(super) fn check_tenant_alignment(
    auth: &AuthContext,
    req: &JsonRpcRequest,
) -> Result<(), HubError> {
    let principal_tenant = auth.principal.tenant_id.trim();
    if principal_tenant.is_empty() || principal_tenant.eq_ignore_ascii_case("shared") {
        return Ok(());
    }
    let Some(msg_tenant) = super::results::message_data_tenant(req) else {
        return Ok(());
    };
    if msg_tenant != principal_tenant {
        return Err(HubError::Auth {
            status: StatusCode::FORBIDDEN,
            code: -32003,
            message: format!(
                "tenant mismatch: principal tenant_id=`{principal_tenant}` vs args tenantId=`{msg_tenant}`"
            ),
        });
    }
    Ok(())
}

fn membership_allow(
    principal: &Principal,
    agent_id: Option<String>,
    assurance: AssuranceLevel,
    fleet: Option<&Fleet>,
) -> AuthorizationDecision {
    let d = AuthorizationDecision::allow(
        principal.agent_id.clone(),
        agent_id,
        assurance,
        vec!["fleet:membership".into()],
    )
    .with_identity_revision(principal.identity_revision);
    match fleet {
        Some(f) => d.with_fleet(f.id.clone(), f.revision),
        None => d,
    }
}

fn membership_deny(
    principal: &Principal,
    agent_id: Option<String>,
    assurance: AssuranceLevel,
    reason: DenialReason,
    fleet: Option<(&str, Option<u64>)>,
) -> HubError {
    let mut d = AuthorizationDecision::deny(
        principal.agent_id.clone(),
        agent_id,
        assurance,
        reason,
        vec!["fleet:membership".into()],
    )
    .with_identity_revision(principal.identity_revision);
    if let Some((fleet_id, rev)) = fleet {
        d.fleet_id = Some(fleet_id.to_string());
        d.fleet_revision = rev;
    }
    audit_decision("fleet.membership", &d);
    let reason = d.reason.map(|r| r.as_str()).unwrap_or("denied");
    HubError::Auth {
        status: StatusCode::FORBIDDEN,
        code: -32003,
        message: format!("403 Forbidden: {reason}"),
    }
}
