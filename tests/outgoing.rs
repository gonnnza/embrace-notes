use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use embrace_notes::application::editing::{
    CheckpointStore, EditorCommand, EditorOutcome, EditorSession,
};
use embrace_notes::application::sync::SyncStatus;
use embrace_notes::infrastructure::filesystem::Notebook;
use git2::{Repository, Signature};

fn fixture() -> (tempfile::TempDir, Repository, Repository) {
    let folder = tempfile::tempdir().unwrap();
    let local = Repository::init(folder.path().join("notes")).unwrap();
    let bare = Repository::init_bare(folder.path().join("remote.git")).unwrap();
    local
        .remote("embrace", bare.path().to_str().unwrap())
        .unwrap();
    (folder, local, bare)
}

fn finished(book: &Notebook) -> SyncStatus {
    let deadline = Instant::now() + Duration::from_secs(5);
    while book.sync_status() == SyncStatus::Sending {
        assert!(Instant::now() < deadline, "push timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
    book.sync_status()
}

fn remote_text(repo: &Repository, path: &str) -> Vec<u8> {
    let tree = repo
        .find_reference("refs/heads/main")
        .unwrap()
        .peel_to_tree()
        .unwrap();
    let entry = tree.get_path(Path::new(path)).unwrap();
    repo.find_blob(entry.id()).unwrap().content().to_vec()
}

#[test]
fn only_explicitly_saved_bytes_are_sent_and_the_user_index_is_untouched() {
    let (_folder, repo, bare) = fixture();
    let root = repo.workdir().unwrap();
    fs::write(root.join("private.md"), "Unrelated").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("private.md")).unwrap();
    index.write().unwrap();
    let before = fs::read(repo.path().join("index")).unwrap();
    fs::create_dir(root.join("work")).unwrap();
    let mut book = Notebook::open(root).unwrap();
    assert_eq!(book.sync_status(), SyncStatus::Ready);
    book.enter("work").unwrap();
    let mut session = EditorSession::new(book.note("Ideas.md", true).unwrap());
    assert_eq!(
        session.handle(EditorCommand::CaptureCheckpoint, &["Saved".into()]),
        EditorOutcome::CheckpointCaptured
    );
    assert_eq!(fs::read(root.join("work/Ideas.md")).unwrap(), b"Saved");
    assert!(session.is_dirty(&["Draft".into()]));
    fs::write(root.join("work/Ideas.md"), "External change").unwrap();
    assert_eq!(finished(&book), SyncStatus::Synced);
    assert_eq!(remote_text(&bare, "work/Ideas.md"), b"Saved");
    assert!(
        bare.find_reference("refs/heads/main")
            .unwrap()
            .peel_to_tree()
            .unwrap()
            .get_name("private.md")
            .is_none()
    );
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), before);
}

#[test]
fn rapid_saves_keep_the_latest_version_and_confirmation_after_reopening() {
    let (_folder, repo, bare) = fixture();
    let root = repo.workdir().unwrap();
    {
        let book = Notebook::open(root).unwrap();
        let mut note = book.note("Ideas.md", true).unwrap();
        for version in 1..=8 {
            note.replace(&[format!("Version {version}")]).unwrap();
        }
        assert_eq!(finished(&book), SyncStatus::Synced);
    }
    assert_eq!(remote_text(&bare, "Ideas.md"), b"Version 8");
    assert_eq!(
        Notebook::open(root).unwrap().sync_status(),
        SyncStatus::Synced
    );
}

#[test]
fn an_unrelated_origin_does_not_enable_automatic_publication() {
    let (_folder, repo, bare) = fixture();
    repo.remote_rename("embrace", "origin").unwrap();
    let book = Notebook::open(repo.workdir().unwrap()).unwrap();
    book.note("Private.md", true)
        .unwrap()
        .replace(&["Local only".into()])
        .unwrap();
    assert_eq!(book.sync_status(), SyncStatus::LocalOnly);
    assert!(bare.find_reference("refs/heads/main").is_err());
}

#[test]
fn failed_local_write_never_creates_an_outgoing_commit() {
    let (_folder, repo, bare) = fixture();
    let root = repo.workdir().unwrap();
    let book = Notebook::open(root).unwrap();
    let mut note = book.note("Ideas.md", true).unwrap();
    fs::write(root.join("Ideas.md"), "Other").unwrap();
    assert!(note.replace(&["Draft".into()]).is_err());
    assert_eq!(book.sync_status(), SyncStatus::Ready);
    assert!(repo.find_reference("refs/embrace/outbox").is_err());
    assert!(bare.find_reference("refs/heads/main").is_err());
}

#[test]
fn pending_changes_survive_restart_and_the_next_save_sends_both_notes() {
    let (folder, repo, bare) = fixture();
    let root = repo.workdir().unwrap();
    let unavailable = folder.path().join("offline");
    fs::rename(bare.path(), &unavailable).unwrap();
    {
        let book = Notebook::open(root).unwrap();
        book.note("One.md", true)
            .unwrap()
            .replace(&["First".into()])
            .unwrap();
        assert_eq!(finished(&book), SyncStatus::Pending);
        assert_eq!(fs::read(root.join("One.md")).unwrap(), b"First");
    }
    fs::rename(unavailable, bare.path()).unwrap();
    let book = Notebook::open(root).unwrap();
    assert_eq!(book.sync_status(), SyncStatus::Pending);
    book.note("Two.md", true)
        .unwrap()
        .replace(&["Second".into()])
        .unwrap();
    assert_eq!(finished(&book), SyncStatus::Synced);
    assert_eq!(remote_text(&bare, "One.md"), b"First");
    assert_eq!(remote_text(&bare, "Two.md"), b"Second");
}

#[test]
fn rejected_push_does_not_overwrite_remote_or_undo_local_save() {
    let (_folder, repo, bare) = fixture();
    let root = repo.workdir().unwrap();
    let book = Notebook::open(root).unwrap();
    let mut note = book.note("Ideas.md", true).unwrap();
    note.replace(&["First".into()]).unwrap();
    assert_eq!(finished(&book), SyncStatus::Synced);
    let previous = bare
        .find_reference("refs/heads/main")
        .unwrap()
        .peel_to_commit()
        .unwrap();
    let signature = Signature::now("Test", "test@example.test").unwrap();
    let changed = bare
        .commit(
            Some("refs/heads/main"),
            &signature,
            &signature,
            "Remote change",
            &previous.tree().unwrap(),
            &[&previous],
        )
        .unwrap();
    note.replace(&["Second".into()]).unwrap();
    assert!(matches!(
        finished(&book),
        SyncStatus::Pending | SyncStatus::Rejected
    ));
    assert_eq!(bare.refname_to_id("refs/heads/main").unwrap(), changed);
    assert_eq!(fs::read(root.join("Ideas.md")).unwrap(), b"Second");
}

#[test]
fn retry_after_reopening_only_pushes_the_saved_snapshot() {
    let (folder, repo, bare) = fixture();
    let root = repo.workdir().unwrap();
    let unavailable = folder.path().join("offline");
    fs::rename(bare.path(), &unavailable).unwrap();
    {
        let book = Notebook::open(root).unwrap();
        assert!(!book.retry_sync());
        book.note("Ideas.md", true)
            .unwrap()
            .replace(&["Saved".into()])
            .unwrap();
        assert_eq!(finished(&book), SyncStatus::Pending);
    }
    let book = Notebook::open(root).unwrap();
    let session = EditorSession::new(book.note("Ideas.md", false).unwrap());
    let draft = ["Unsaved text".to_string()];
    let saved = repo.refname_to_id("refs/embrace/outbox").unwrap();
    assert!(session.is_dirty(&draft));
    assert!(book.retry_sync());
    assert_eq!(finished(&book), SyncStatus::Pending);
    fs::rename(unavailable, bare.path()).unwrap();
    assert!(book.retry_sync());
    assert_eq!(finished(&book), SyncStatus::Synced);
    assert!(!book.retry_sync());
    assert_eq!(bare.refname_to_id("refs/heads/main").unwrap(), saved);
    assert_eq!(remote_text(&bare, "Ideas.md"), b"Saved");
    assert_eq!(fs::read(root.join("Ideas.md")).unwrap(), b"Saved");
    assert!(session.is_dirty(&draft));
}
