use std::path::Path;

/// Status of the notebook's saved changes, independent of any editor draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStatus {
    LocalOnly,
    Ready,
    Sending,
    Synced,
    Pending,
    Rejected,
    AccessDenied,
    QueueError,
}

pub trait SavedChanges {
    fn saved(&self, relative: &Path, contents: &[u8]);
    fn retry(&self) -> bool;
    fn status(&self) -> SyncStatus;
}
