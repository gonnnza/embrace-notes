/// Compare the current editor contents with the last acknowledged snapshot.
pub fn has_unsaved_changes(draft: &[String], checkpoint: &[String]) -> bool {
    draft != checkpoint
}
