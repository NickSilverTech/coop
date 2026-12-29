//! Crate-wide errors — one type for adapters, domain, and Temporal activities.
//!
//! Call sites return [`Result`]; activities use [`.or_activity()`](IntoActivityResult)
//! so retryable vs permanent is decided here, not per function.

use temporalio_sdk::activities::ActivityError;
use temporalio_sdk::ApplicationFailure;

/// Process / Coop integration failure.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Invalid or incomplete fleet roster (permanent).
    #[error("fleet `{fleet_id}`: {message}")]
    Fleet { fleet_id: String, message: String },
    /// HTTP transport or non-2xx from Coop.
    #[error("coop http: {0}")]
    Http(#[from] reqwest::Error),
    /// JSON-RPC `error` from Coop `/a2a`.
    #[error("coop a2a `{skill}`: {message}")]
    A2a { skill: String, message: String },
    /// Sequence returned hop `status: error` (usually transient upstream).
    #[error("sequence hop error(s): {details}")]
    Hop { details: String },
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn fleet(fleet_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Fleet {
            fleet_id: fleet_id.into(),
            message: message.into(),
        }
    }

    pub fn a2a(skill: impl Into<String>, message: impl Into<String>) -> Self {
        Self::A2a {
            skill: skill.into(),
            message: message.into(),
        }
    }

    pub fn hop(details: impl Into<String>) -> Self {
        Self::Hop {
            details: details.into(),
        }
    }

    /// Kind string for Temporal ApplicationFailure `type`.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Fleet { .. } => "FleetError",
            Self::Http(_) => "HttpError",
            Self::A2a { .. } => "A2aError",
            Self::Hop { .. } => "HopError",
        }
    }

    /// Permanent → do not retry activity; transient → Temporal retries.
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Fleet { .. } => false,
            Self::Hop { .. } | Self::A2a { .. } => true,
            Self::Http(e) => match e.status().map(|s| s.as_u16()) {
                Some(429) | Some(408) => true,
                Some(code) if (400..500).contains(&code) => false,
                _ => true, // network / 5xx / no status
            },
        }
    }

    /// Map to Temporal activity failure (retry policy lives here, not in each activity).
    pub fn into_activity_error(self) -> ActivityError {
        let type_name = self.type_name().to_string();
        let non_retryable = !self.is_retryable();
        let failure = ApplicationFailure::builder(self)
            .type_name(type_name)
            .non_retryable(non_retryable)
            .build();
        ActivityError::application(failure)
    }
}

/// Activity return helper: `coop_call().await.or_activity()?`
pub trait IntoActivityResult<T> {
    fn or_activity(self) -> std::result::Result<T, ActivityError>;
}

impl<T> IntoActivityResult<T> for Result<T> {
    fn or_activity(self) -> std::result::Result<T, ActivityError> {
        self.map_err(Error::into_activity_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleet_not_retryable_hop_is() {
        assert!(!Error::fleet("x", "bad").is_retryable());
        assert!(Error::hop("contract.draft:2").is_retryable());
        assert!(Error::a2a("procurement.sequence", "upstream").is_retryable());
    }

    #[test]
    fn error_display_and_type_names() {
        let fleet = Error::fleet("f1", "has no members");
        assert_eq!(fleet.to_string(), "fleet `f1`: has no members");
        assert_eq!(fleet.type_name(), "FleetError");

        let a2a = Error::a2a("prepilot.plan", "timeout");
        assert_eq!(a2a.to_string(), "coop a2a `prepilot.plan`: timeout");
        assert_eq!(a2a.type_name(), "A2aError");

        let hop = Error::hop("draft:1");
        assert_eq!(hop.to_string(), "sequence hop error(s): draft:1");
        assert_eq!(hop.type_name(), "HopError");
    }
}
