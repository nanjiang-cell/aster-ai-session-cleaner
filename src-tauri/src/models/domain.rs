//! Domain enums shared with the database schema and the frontend.
//!
//! P1 defines the contracts only. No live scanning, indexing or file
//! operations are implemented yet.

use serde::{Deserialize, Serialize};

/// Activity state of an AI agent.
///
/// Deliberately separates process liveness from actual work: a live process
/// is not proof that the agent is currently working.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentActivityState {
    /// The agent window is in the foreground.
    Foreground,
    /// The process is running but not in the foreground.
    Background,
    /// Recent file activity attributable to this agent was observed.
    FileActive,
    /// Indirect signals suggest the agent may be working.
    SuspectedWorking,
    /// No recent activity; candidate for being idle.
    IdleCandidate,
    /// The process instance has exited.
    Exited,
    /// Not enough information to classify.
    Unknown,
}

/// How strongly a file is attributed to AI activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactOrigin {
    AiGenerated,
    AiModified,
    AiDeleted,
    Unknown,
}

/// Lifecycle state of a quarantined file record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuarantineState {
    Quarantined,
    Restored,
    Purged,
}

/// Lifecycle state of a session. Mirrors `SessionStatus` in TypeScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Active,
    Idle,
    Ended,
    Unknown,
}

/// Whether a session is attributed to an agent product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionAttribution {
    Attributed,
    Unassigned,
}

/// How a session → agent attribution was established.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributionSource {
    Adapter,
    Manual,
    Unknown,
}

/// How a session → workspace link was established.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceLinkSource {
    Metadata,
    Manual,
    Unknown,
}

/// Result of trying to recognise the source of a session file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionRecognitionStatus {
    Recognized,
    Ambiguous,
    UnsupportedFormat,
    Unrecognized,
}

/// Availability of a session source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionSourceStatus {
    Available,
    Missing,
    Unreadable,
    Unsupported,
    Unknown,
}

/// Whether the client adapter can parse message content for a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionContentSupport {
    Supported,
    Unsupported,
    Unavailable,
}

/// Stable identity of a running process instance.
///
/// A PID alone is never a permanent identifier: it can be reused by the OS.
/// An instance is identified by its internal `id` and correlated by the pair
/// `(pid, started_at)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessIdentity {
    pub id: String,
    pub pid: u32,
    pub started_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_state_serializes_as_snake_case() {
        let json = serde_json::to_string(&AgentActivityState::SuspectedWorking).expect("serialize");
        assert_eq!(json, "\"suspected_working\"");
    }

    #[test]
    fn process_identity_uses_camel_case() {
        let identity = ProcessIdentity {
            id: "proc-1".into(),
            pid: 4242,
            started_at: "2026-12-26T08:00:00Z".into(),
        };
        let json = serde_json::to_value(&identity).expect("serialize");
        assert_eq!(json["startedAt"], "2026-12-26T08:00:00Z");
        assert_eq!(json["pid"], 4242);
    }

    #[test]
    fn session_enums_serialize_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&SessionStatus::Active).expect("serialize"),
            "\"active\""
        );
        assert_eq!(
            serde_json::to_string(&SessionAttribution::Unassigned).expect("serialize"),
            "\"unassigned\""
        );
        assert_eq!(
            serde_json::to_string(&AttributionSource::Manual).expect("serialize"),
            "\"manual\""
        );
        assert_eq!(
            serde_json::to_string(&WorkspaceLinkSource::Metadata).expect("serialize"),
            "\"metadata\""
        );
        assert_eq!(
            serde_json::to_string(&SessionRecognitionStatus::UnsupportedFormat).expect("serialize"),
            "\"unsupported_format\""
        );
        assert_eq!(
            serde_json::to_string(&SessionSourceStatus::Missing).expect("serialize"),
            "\"missing\""
        );
        assert_eq!(
            serde_json::to_string(&SessionContentSupport::Unavailable).expect("serialize"),
            "\"unavailable\""
        );
    }
}
