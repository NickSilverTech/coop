//! Fleet membership & tenant-alignment adapter over `coop_domain::Fleet`.

use super::{dev_open_fleets, AuthContext, HubError};
use crate::models::{audit_decision, JsonRpcRequest};
use axum::http::StatusCode;
use coop_domain::{AssuranceLevel, AuthorizationDecision, Fleet, Principal};

pub(super) fn authorize_fleet_member(
    fleets: &[Fleet],
    principal: &Principal,
    fleet_id: &str,
    assurance: AssuranceLevel,
) -> Result<AuthorizationDecision, HubError> {
    Fleet::authorize_member(fleets, principal, fleet_id, assurance, dev_open_fleets())
        .map_err(|d| audit_and_map_denial(*d))
}

pub(super) fn authorize_fleet_target(
    fleets: &[Fleet],
    principal: &Principal,
    target_id: &str,
    assurance: AssuranceLevel,
) -> Result<AuthorizationDecision, HubError> {
    Fleet::authorize_target(fleets, principal, target_id, assurance, dev_open_fleets())
        .map_err(|d| audit_and_map_denial(*d))
}

fn audit_and_map_denial(d: AuthorizationDecision) -> HubError {
    audit_decision("fleet.membership", &d);
    let reason = d.reason.map(|r| r.as_str()).unwrap_or("denied");
    HubError::Auth {
        status: StatusCode::FORBIDDEN,
        code: -32003,
        message: format!("403 Forbidden: {reason}"),
    }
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
