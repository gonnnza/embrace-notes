use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use embrace_notes::application::editing::CheckpointStore;
use embrace_notes::application::sync::SyncStatus;
use embrace_notes::infrastructure::filesystem::Notebook;
use embrace_notes::infrastructure::git::load_pending;
use git2::Repository;

#[test]
fn moving_a_note_rebases_both_directions_and_preserves_occupied_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("work")).unwrap();
    fs::create_dir(root.join("personal")).unwrap();
    fs::write(
        root.join("work/Ideas.md"),
        "[Next](Next.md)\n[Self](Ideas.md)",
    )
    .unwrap();
    fs::write(root.join("work/Next.md"), "[Back](Ideas.md#start)").unwrap();
    fs::write(root.join("personal/Ideas.md"), "Other").unwrap();
    fs::write(
        root.join("Index.md"),
        "[One](work/Ideas.md) [Other](personal/Ideas.md)",
    )
    .unwrap();
    let mut book = Notebook::open(root).unwrap();
    book.enter("work").unwrap();
    assert!(
        book.move_note("Ideas.md", Path::new("personal/Ideas.md"))
            .is_err()
    );
    assert!(
        book.move_note("Ideas.md", Path::new("../outside.md"))
            .is_err()
    );
    let target = Path::new("personal/New ideas.md");
    book.move_note("Ideas.md", target).unwrap();
    assert_eq!(
        fs::read_to_string(root.join(target)).unwrap(),
        "[Next](../work/Next.md)\n[Self](New%20ideas.md)"
    );
    assert_eq!(
        fs::read_to_string(root.join("work/Next.md")).unwrap(),
        "[Back](../personal/New%20ideas.md#start)"
    );
    assert_eq!(
        fs::read_to_string(root.join("Index.md")).unwrap(),
        "[One](personal/New%20ideas.md) [Other](personal/Ideas.md)"
    );
    assert_eq!(book.backlinks(target).unwrap().len(), 2);
    assert_eq!(
        fs::read_to_string(root.join("personal/Ideas.md")).unwrap(),
        "Other"
    );
}

#[test]
fn local_history_survives_restart_and_loading_alone_never_restores() {
    let dir = tempfile::tempdir().unwrap();
    let path = Path::new("Ideas.md");
    let book = Notebook::open(dir.path()).unwrap();
    let mut file = book.note("Ideas.md", true).unwrap();
    file.replace(&["Original".into()]).unwrap();
    assert!(book.history(path).unwrap().is_empty());
    file.replace(&["Second".into()]).unwrap();
    file.replace(&["Current".into()]).unwrap();
    let reopened = Notebook::open(dir.path()).unwrap();
    let history = reopened.history(path).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[1].text, "Original");
    assert_eq!(
        fs::read_to_string(dir.path().join(path)).unwrap(),
        "Current"
    );
    assert!(reopened.history(Path::new("../Ideas.md")).is_err());
}

fn wait(book: &Notebook) -> SyncStatus {
    let start = Instant::now();
    while matches!(
        book.sync_status(),
        SyncStatus::Sending | SyncStatus::Receiving
    ) {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    book.sync_status()
}

fn pair() -> (tempfile::TempDir, Notebook, Notebook) {
    let dir = tempfile::tempdir().unwrap();
    let bare = Repository::init_bare(dir.path().join("remote")).unwrap();
    bare.set_head("refs/heads/main").unwrap();
    let open = |name| {
        let repo = Repository::init(dir.path().join(name)).unwrap();
        repo.remote("embrace", bare.path().to_str().unwrap())
            .unwrap();
        Notebook::open(repo.workdir().unwrap()).unwrap()
    };
    let first = open("first");
    let second = open("second");
    (dir, first, second)
}

fn save(book: &Notebook, name: &str, create: bool, text: &str) {
    book.note(name, create)
        .unwrap()
        .replace(&[text.to_owned()])
        .unwrap();
}

fn receive(book: &Notebook) {
    assert!(book.receive());
    assert_eq!(wait(book), SyncStatus::Incoming);
    book.apply_received().unwrap();
}

#[test]
fn automatic_receive_and_external_edits_are_safe_across_two_copies() {
    let (dir, first, second) = pair();
    save(&first, "A.md", true, "Original");
    assert_eq!(wait(&first), SyncStatus::Synced);
    second.poll_sync();
    assert_eq!(wait(&second), SyncStatus::Incoming);
    assert!(!dir.path().join("second/A.md").exists());
    second.apply_received().unwrap();
    assert_eq!(second.note("A.md", false).unwrap().lines(), ["Original"]);
    save(&first, "A.md", false, "Remote");
    save(&first, "B.md", true, "New");
    assert_eq!(wait(&first), SyncStatus::Synced);
    fs::write(dir.path().join("second/A.md"), "External").unwrap();
    assert!(second.receive());
    assert_eq!(wait(&second), SyncStatus::Incoming);
    assert!(second.incoming_affects(Path::new("A.md")).unwrap());
    assert!(!second.incoming_affects(Path::new("Unrelated.md")).unwrap());
    assert!(second.apply_received().is_err());
    assert_eq!(second.sync_status(), SyncStatus::Review);
    assert_eq!(second.note("A.md", false).unwrap().lines(), ["External"]);
    assert!(!dir.path().join("second/B.md").exists());
}

#[test]
fn compatible_divergence_integrates_without_losing_either_note() {
    let (_dir, first, second) = pair();
    save(&first, "Base.md", true, "Base");
    assert_eq!(wait(&first), SyncStatus::Synced);
    receive(&second);
    save(&first, "Remote.md", true, "Remote");
    assert_eq!(wait(&first), SyncStatus::Synced);
    save(&second, "Local.md", true, "Local");
    assert_eq!(wait(&second), SyncStatus::Rejected);
    receive(&second);
    assert_eq!(wait(&second), SyncStatus::Synced);
    receive(&first);
    for book in [&first, &second] {
        assert_eq!(book.note("Local.md", false).unwrap().lines(), ["Local"]);
        assert_eq!(book.note("Remote.md", false).unwrap().lines(), ["Remote"]);
    }
}

#[test]
fn history_includes_versions_from_the_local_git_repository() {
    let (dir, first, second) = pair();
    save(&first, "A.md", true, "Original");
    assert_eq!(wait(&first), SyncStatus::Synced);
    save(&first, "A.md", false, "New");
    assert_eq!(wait(&first), SyncStatus::Synced);
    receive(&second);
    let versions = second.history(Path::new("A.md")).unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].text, "Original");
    assert_eq!(fs::read(dir.path().join("second/A.md")).unwrap(), b"New");
}

#[test]
fn receiving_from_a_new_empty_remote_does_not_report_a_failed_save() {
    let (_dir, first, _second) = pair();
    first.poll_sync();
    assert_eq!(wait(&first), SyncStatus::Ready);
}

#[test]
fn reopening_after_a_transient_send_failure_retries_only_the_saved_version() {
    let (dir, first, second) = pair();
    let remote = dir.path().join("remote");
    let unavailable = dir.path().join("unavailable");
    fs::rename(&remote, &unavailable).unwrap();
    save(&first, "Note.md", true, "Saved");
    assert_eq!(wait(&first), SyncStatus::Pending);
    drop(first);
    let root = dir.path().join("first");
    // A missing local remote has an ambiguous cause. Simulate the marker left
    // by the worker after an explicitly classified transient network failure.
    fs::write(root.join(".git/embrace-outgoing/network-failure"), "").unwrap();
    fs::write(root.join("Note.md"), "External change").unwrap();
    fs::rename(unavailable, remote).unwrap();
    let reopened = Notebook::open(&root).unwrap();
    assert_eq!(reopened.sync_status(), SyncStatus::Offline);
    reopened.poll_sync();
    assert_eq!(wait(&reopened), SyncStatus::Synced);
    receive(&second);
    assert_eq!(second.note("Note.md", false).unwrap().lines(), ["Saved"]);
    assert_eq!(fs::read(root.join("Note.md")).unwrap(), b"External change");
}

#[test]
fn two_conflicts_can_select_different_sides_in_one_resolution() {
    let (dir, first, second) = pair();
    for name in ["A.md", "B.md"] {
        save(&first, name, true, "Base");
    }
    assert_eq!(wait(&first), SyncStatus::Synced);
    receive(&second);
    for name in ["A.md", "B.md"] {
        save(&first, name, false, "Remote");
    }
    assert_eq!(wait(&first), SyncStatus::Synced);
    let remote = dir.path().join("remote");
    let offline = dir.path().join("offline");
    fs::rename(&remote, &offline).unwrap();
    for name in ["A.md", "B.md"] {
        save(&second, name, false, "Local");
    }
    assert_eq!(wait(&second), SyncStatus::Pending);
    fs::rename(offline, remote).unwrap();
    assert!(second.retry_sync());
    assert!(matches!(wait(&second), SyncStatus::Conflicted(_)));
    let conflicts = second.conflicts().unwrap();
    assert_eq!(conflicts.len(), 2);
    second
        .resolve(&[
            (conflicts[0].path.clone(), conflicts[0].local.clone()),
            (conflicts[1].path.clone(), conflicts[1].remote.clone()),
        ])
        .unwrap();
    assert_eq!(wait(&second), SyncStatus::Synced);
    receive(&first);
    for notebook in [&first, &second] {
        assert_eq!(notebook.note("A.md", false).unwrap().lines(), ["Local"]);
        assert_eq!(notebook.note("B.md", false).unwrap().lines(), ["Remote"]);
    }
}

#[test]
fn recovery_requires_confirmation_and_rechecks_all_files() {
    let (dir, first, second) = pair();
    save(&first, "A.md", true, "Base");
    save(&first, "B.md", true, "Base");
    assert_eq!(wait(&first), SyncStatus::Synced);
    receive(&second);
    save(&first, "A.md", false, "Next");
    save(&first, "B.md", false, "Next");
    assert_eq!(wait(&first), SyncStatus::Synced);
    assert!(second.receive());
    assert_eq!(wait(&second), SyncStatus::Incoming);
    drop(second);
    let root = dir.path().join("second");
    let repo = Repository::open(&root).unwrap();
    let original = repo
        .find_reference("refs/embrace/outbox")
        .unwrap()
        .peel_to_commit()
        .unwrap();
    let next = repo
        .find_reference("refs/embrace/incoming")
        .unwrap()
        .peel_to_commit()
        .unwrap();
    let signature = git2::Signature::now("Test", "test@example.test").unwrap();
    repo.commit(
        Some("refs/embrace/integration/applying"),
        &signature,
        &signature,
        "receive",
        &next.tree().unwrap(),
        &[&next, &original],
    )
    .unwrap();
    // Simulate an interrupted checkout, followed by an independent edit.
    fs::write(root.join("A.md"), "Next").unwrap();
    fs::write(root.join("B.md"), "External").unwrap();
    let reopened = Notebook::open(&root).unwrap();
    reopened.poll_sync();
    assert_eq!(reopened.sync_status(), SyncStatus::Recovery);
    assert!(!reopened.retry_sync());
    assert!(!reopened.receive());
    assert!(reopened.apply_received().is_err());
    assert_eq!(fs::read(root.join("B.md")).unwrap(), b"External");
    fs::write(root.join("B.md"), "Base").unwrap();
    reopened.apply_received().unwrap();
    assert_eq!(reopened.sync_status(), SyncStatus::Synced);
    assert_eq!(fs::read(root.join("A.md")).unwrap(), b"Next");
    assert_eq!(fs::read(root.join("B.md")).unwrap(), b"Next");
    assert!(
        repo.find_reference("refs/embrace/integration/applying")
            .is_err()
    );
}

#[test]
fn conflict_resolution_is_explicit_and_produces_a_two_parent_commit() {
    let (dir, first, second) = pair();
    save(&first, "A.md", true, "Base");
    assert_eq!(wait(&first), SyncStatus::Synced);
    receive(&second);
    save(&first, "A.md", false, "Remote");
    assert_eq!(wait(&first), SyncStatus::Synced);
    save(&second, "A.md", false, "Local");
    assert!(matches!(wait(&second), SyncStatus::Conflicted(_)));
    let conflicts = second.conflicts().unwrap();
    assert_eq!(conflicts[0].local.as_deref(), Some("Local"));
    assert_eq!(conflicts[0].remote.as_deref(), Some("Remote"));
    assert!(second.resolve(&[]).is_err());
    assert_eq!(second.note("A.md", false).unwrap().lines(), ["Local"]);
    second
        .resolve(&[("A.md".into(), Some("Combined".into()))])
        .unwrap();
    assert_eq!(wait(&second), SyncStatus::Synced);
    let repo = Repository::open(dir.path().join("second")).unwrap();
    assert!(load_pending(&repo).unwrap().is_none());
    let commit = repo
        .find_reference("refs/embrace/outbox")
        .unwrap()
        .peel_to_commit()
        .unwrap();
    assert_eq!(commit.parent_count(), 2);
    receive(&first);
    assert_eq!(first.note("A.md", false).unwrap().lines(), ["Combined"]);
}
