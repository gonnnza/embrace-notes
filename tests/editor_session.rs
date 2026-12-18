use embrace_notes::application::editing::{EditorCommand, EditorOutcome, EditorSession};
use embrace_notes::infrastructure::memory_checkpoint::MemoryCheckpoint;

#[test]
fn editing_session_handles_checkpoints_without_a_terminal_or_git() {
    let original = ["Original".to_owned()];
    let edited = ["Edited".to_owned()];
    let mut session = EditorSession::new(MemoryCheckpoint::new(original.to_vec()));

    assert!(!session.is_dirty(&original));
    assert!(session.is_dirty(&edited));
    assert_eq!(
        session.handle(EditorCommand::CaptureCheckpoint, &edited),
        EditorOutcome::CheckpointCaptured
    );
    assert!(!session.is_dirty(&edited));
    assert_eq!(
        session.handle(EditorCommand::RequestExit, &edited),
        EditorOutcome::Exit
    );
}

#[test]
fn exit_confirmation_cannot_write_a_checkpoint() {
    let original = ["Original".to_owned()];
    let edited = ["Draft".to_owned()];
    let mut session = EditorSession::new(MemoryCheckpoint::new(original.to_vec()));

    assert_eq!(
        session.handle(EditorCommand::RequestExit, &edited),
        EditorOutcome::Stay
    );
    assert!(session.confirming_exit());
    assert_eq!(
        session.handle(EditorCommand::CaptureCheckpoint, &edited),
        EditorOutcome::Stay
    );
    assert_eq!(session.checkpoint(), original);
    assert_eq!(
        session.handle(EditorCommand::ResumeEditing, &edited),
        EditorOutcome::Stay
    );
    assert!(!session.confirming_exit());
    assert!(session.is_dirty(&edited));

    session.handle(EditorCommand::RequestExit, &edited);
    assert_eq!(
        session.handle(EditorCommand::DiscardAndExit, &edited),
        EditorOutcome::Exit
    );
    assert_eq!(session.checkpoint(), original);
}
