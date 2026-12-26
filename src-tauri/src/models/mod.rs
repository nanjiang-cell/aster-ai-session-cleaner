//! Data contracts shared between the Rust backend and the TypeScript frontend.
//!
//! All structs serialize to camelCase JSON so the frontend types map 1:1.

pub mod app_info;
pub mod database;
pub mod deletion;
pub mod domain;
pub mod environment;

pub use app_info::{AppInfo, RuntimePathsInfo};
pub use database::{BackupResult, DatabaseStatus, SchemaMigrationInfo};
pub use domain::{
    AgentActivityState, ArtifactOrigin, AttributionSource, ProcessIdentity, QuarantineState,
    SessionAttribution, SessionContentSupport, SessionRecognitionStatus, SessionSourceStatus,
    SessionStatus, WorkspaceLinkSource,
};
pub use environment::EnvironmentSnapshot;
