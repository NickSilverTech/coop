//! Registry presentation — Agent Card, fleets, connect (Registry BC).

mod connect;
mod fleets;

use super::AppState;
use crate::card::build_card;
use axum::extract::State;
use axum::response::IntoResponse;
use axum::Json;

pub use connect::connect_agent;
pub use fleets::{
    create_fleet, delete_fleet_member, get_fleet, list_fleets, patch_fleet, put_fleet_member,
    CreateFleetBody, PatchFleetBody, UpsertMemberBody,
};

pub async fn agent_card(State(s): State<AppState>) -> impl IntoResponse {
    let mcp = s
        .mcp
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    Json(build_card(&s.public_url, s.hub.agents(), &s.auth, &mcp))
}
