//! A2A domain types — tasks and messages (no product/domain skills).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: Uuid,
    pub skill: String,
    pub status: TaskStatus,
    pub messages: Vec<Message>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<Artifact>,
}

impl Task {
    pub fn completed(skill: &str, artifact: Artifact, echo: Message) -> Self {
        Self::with_status(skill, TaskStatus::Completed, artifact, echo)
    }

    pub fn with_status(skill: &str, status: TaskStatus, artifact: Artifact, echo: Message) -> Self {
        Self {
            id: Uuid::new_v4(),
            skill: skill.into(),
            status,
            messages: vec![echo],
            artifact: Some(artifact),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Submitted,
    Working,
    Completed,
    Failed,
    InputRequired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub parts: Vec<Part>,
}

impl Message {
    pub fn data_part<T: for<'de> Deserialize<'de>>(&self) -> Option<T> {
        self.parts.iter().find_map(|p| match p {
            Part::Data { data } => serde_json::from_value(data.clone()).ok(),
            _ => None,
        })
    }

    pub fn data_value(&self) -> Option<serde_json::Value> {
        self.parts.iter().find_map(|p| match p {
            Part::Data { data } => Some(data.clone()),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Part {
    Text { text: String },
    Data { data: serde_json::Value },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub name: String,
    pub mime_type: String,
    pub data: serde_json::Value,
}

pub fn completed_task(skill: &str, artifact: Artifact, echo: Message) -> Task {
    Task::completed(skill, artifact, echo)
}

pub fn task_with_status(
    skill: &str,
    status: TaskStatus,
    artifact: Artifact,
    echo: Message,
) -> Task {
    Task::with_status(skill, status, artifact, echo)
}

/// Subset of a tool descriptor used to shape hop arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolSchema {
    pub properties: Vec<String>,
    pub required: Vec<String>,
    pub write: bool,
}

impl ToolSchema {
    pub fn from_mcp_tool(tool: &serde_json::Value) -> Option<Self> {
        let name = tool.get("name").and_then(|v| v.as_str())?;
        if name.is_empty() {
            return None;
        }
        let properties = tool
            .pointer("/inputSchema/properties")
            .and_then(|v| v.as_object())
            .map(|obj| obj.keys().cloned().collect())
            .unwrap_or_default();
        let required = tool
            .pointer("/inputSchema/required")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let read_only = tool
            .pointer("/annotations/readOnlyHint")
            .and_then(|v| v.as_bool());
        let destructive = tool
            .pointer("/annotations/destructiveHint")
            .and_then(|v| v.as_bool());
        Some(Self {
            properties,
            required,
            write: destructive == Some(true) || read_only == Some(false),
        })
    }

    pub fn accepts(&self, key: &str) -> bool {
        self.properties.iter().any(|k| k == key)
    }
}

pub fn tenant_from_data(data: &serde_json::Value) -> Option<String> {
    ["tenant_id", "tenantId", "tenant"]
        .iter()
        .find_map(|key| data.get(*key).and_then(|v| v.as_str()))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn summarize_hops(hops: &[serde_json::Value]) -> Vec<serde_json::Value> {
    hops.iter()
        .map(|h| {
            serde_json::json!({
                "id": h.get("id"),
                "target_agent": h.get("target_agent"),
                "skill": h.get("skill"),
                "status": h.get("status"),
                "error": h.get("error"),
                "quality": h.get("quality"),
            })
        })
        .collect()
}

/// Compact hop table from a sequence artifact JSON string (for Redis `hops_json`).
pub fn hops_summary_json(artifact_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(artifact_json).ok()?;
    let hops = v
        .pointer("/artifact/data/hops")
        .or_else(|| v.pointer("/data/hops"))
        .or_else(|| v.get("hops"))?
        .as_array()?;
    serde_json::to_string(&summarize_hops(hops)).ok()
}
