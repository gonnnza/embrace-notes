use std::path::Path;
use std::sync::Arc;

/// Status of the notebook's saved changes, independent of any editor draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncStatus {
    LocalOnly,
    Ready,
    Sending,
    Offline,
    Synced,
    Pending,
    Rejected,
    Conflicted(Arc<[String]>),
    AccessDenied,
    QueueError,
}

pub trait SavedChanges {
    fn saved(&self, relative: &Path, contents: &[u8]);
    fn retry(&self) -> bool;
    fn status(&self) -> SyncStatus;
}
