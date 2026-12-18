use crate::domain::drafts::has_unsaved_changes;

/// The checkpoint must only advance after a successful write.
pub trait CheckpointStore {
    fn lines(&self) -> &[String];
    fn replace(&mut self, draft: &[String]) -> std::io::Result<()>;
}

#[derive(Clone, Copy)]
pub enum EditorCommand {
    CaptureCheckpoint,
    RequestExit,
    ResumeEditing,
    DiscardAndExit,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EditorOutcome {
    Stay,
    CheckpointCaptured,
    SaveFailed(String),
    Exit,
}

pub struct EditorSession<S> {
    checkpoint: S,
    confirming_exit: bool,
}

impl<S: CheckpointStore> EditorSession<S> {
    pub fn new(checkpoint: S) -> Self {
        Self {
            checkpoint,
            confirming_exit: false,
        }
    }

    pub fn checkpoint(&self) -> &[String] {
        self.checkpoint.lines()
    }

    pub fn is_dirty(&self, draft: &[String]) -> bool {
        has_unsaved_changes(draft, self.checkpoint())
    }

    pub fn confirming_exit(&self) -> bool {
        self.confirming_exit
    }

    pub fn handle(&mut self, command: EditorCommand, draft: &[String]) -> EditorOutcome {
        use EditorCommand::*;
        use EditorOutcome::*;

        match (self.confirming_exit, command) {
            (true, ResumeEditing) => {
                self.confirming_exit = false;
                Stay
            }
            (true, DiscardAndExit) => Exit,
            (false, CaptureCheckpoint) => match self.checkpoint.replace(draft) {
                Ok(()) => CheckpointCaptured,
                Err(error) => SaveFailed(error.to_string()),
            },
            (false, RequestExit) if self.is_dirty(draft) => {
                self.confirming_exit = true;
                Stay
            }
            (false, RequestExit) => Exit,
            _ => Stay,
        }
    }
}
