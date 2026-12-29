//! Temporal workflows — ContractPipeline, TenantOnboarding, and PrePilotAnalysis.

pub mod activities;
pub mod adapters;
pub mod domain;
pub mod error;
pub mod workflows;

pub use activities::CoopActivities;
pub use coop_recipes::{
    event_names, events, next_event, resolve_sequence, stage_for, ResolvedSequence, SequenceHop,
};
pub use domain::{
    ContractPipelineInput, ContractPipelineResult, DraftPackage, GateCommand, GateDecision,
    GateDecisionKind, HopResult, HopStatus, InvokeSkillArgs, CONTRACT_PIPELINE_DRAFT, TASK_QUEUE,
};
pub use error::{Error, Result as CoopTemporalResult};
pub use workflows::onboard::{
    TenantOnboarding, TenantOnboardingInput, TenantOnboardingResult, REVIEW_TENANT,
};
pub use workflows::prepilot::{
    AnswerBatch, PrePilotAnalysis, PrePilotAnalysisInput, PrePilotAnalysisResult,
};
pub use workflows::ContractPipeline;

use temporalio_client::{
    envconfig::LoadClientConfigProfileOptions, Client, ClientOptions, Connection,
};

/// Connect to Temporal from env (`TEMPORAL_ADDRESS`, `TEMPORAL_NAMESPACE`, `TEMPORAL_API_KEY`).
/// With `TEMPORAL_API_KEY` the SDK enables TLS + Bearer (Temporal Cloud).
pub async fn connect() -> anyhow::Result<Client> {
    let (conn_opts, client_opts) =
        ClientOptions::load_from_config(LoadClientConfigProfileOptions::default())
            .map_err(|e| anyhow::anyhow!("temporal config: {e}"))?;
    let connection = Connection::connect(conn_opts).await?;
    Ok(Client::new(connection, client_opts)?)
}

/// Truthy env flag (`1`, `true`, `yes`, case-insensitive).
pub fn env_flag(name: &str) -> bool {
    matches!(
        std::env::var(name)
            .ok()
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes"
    )
}
