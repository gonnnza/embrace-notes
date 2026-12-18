use std::fs;

use embrace_notes::infrastructure::git::{IntegrationOutcome, load_pending, prepare_integration};
use git2::{ErrorCode, FileMode, Oid, Repository, Signature};
use tempfile::TempDir;

fn commit(repo: &Repository, parent: Option<Oid>, files: &[(&str, &str)]) -> Oid {
    let parent = parent.map(|id| repo.find_commit(id).unwrap());
    let base = parent.as_ref().map(|c| c.tree().unwrap());
    let mut tree = repo.treebuilder(base.as_ref()).unwrap();
    for (name, content) in files {
        let blob = repo.blob(content.as_bytes()).unwrap();
        tree.insert(name, blob, FileMode::Blob.into()).unwrap();
    }
    let tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let signature = Signature::now("Test", "test@example.test").unwrap();
    let parents = parent.iter().collect::<Vec<_>>();
    repo.commit(None, &signature, &signature, "Test note", &tree, &parents)
        .unwrap()
}

fn fixture() -> (TempDir, Repository, Oid) {
    let folder = tempfile::tempdir().unwrap();
    let repo = Repository::init(folder.path()).unwrap();
    let base = commit(&repo, None, &[("note.md", "Original\n")]);
    (folder, repo, base)
}

fn checkout_local(repo: &Repository, local: Oid) {
    repo.reference("refs/heads/local", local, true, "Test checkout")
        .unwrap();
    repo.set_head("refs/heads/local").unwrap();
    repo.checkout_head(None).unwrap();
}

#[test]
fn fast_forward_is_recovered_without_checking_out_the_remote() {
    let (folder, repo, base) = fixture();
    checkout_local(&repo, base);
    let remote = commit(&repo, Some(base), &[("note.md", "Remote\n")]);

    let plan = prepare_integration(&repo, remote).unwrap().unwrap();
    assert_eq!(
        plan.outcome,
        IntegrationOutcome::FastForward {
            tree: repo.find_commit(remote).unwrap().tree_id()
        }
    );
    drop(repo);

    let reopened = Repository::open(folder.path()).unwrap();
    assert_eq!(load_pending(&reopened).unwrap(), Some(plan));
    assert_eq!(reopened.head().unwrap().target(), Some(base));
    assert_eq!(
        fs::read_to_string(folder.path().join("note.md")).unwrap(),
        "Original\n"
    );
}

#[test]
fn non_overlapping_changes_merge_without_touching_the_visible_copy_or_index() {
    let (folder, repo, base) = fixture();
    let local = commit(&repo, Some(base), &[("local.md", "Local change\n")]);
    let remote = commit(&repo, Some(base), &[("remote.md", "Remote change\n")]);
    checkout_local(&repo, local);
    fs::write(folder.path().join("note.md"), "Uncommitted text\n").unwrap();
    let index_path = repo.path().join("index");
    let index_before = fs::read(&index_path).unwrap();

    let plan = prepare_integration(&repo, remote).unwrap().unwrap();
    let IntegrationOutcome::Merged { tree } = plan.outcome else {
        panic!("expected a merged candidate");
    };
    let candidate = repo.find_tree(tree).unwrap();
    assert!(candidate.get_name("local.md").is_some());
    assert!(candidate.get_name("remote.md").is_some());
    assert_eq!(repo.head().unwrap().target(), Some(local));
    assert_eq!(fs::read(index_path).unwrap(), index_before);
    assert!(!folder.path().join("remote.md").exists());
    assert_eq!(
        fs::read_to_string(folder.path().join("note.md")).unwrap(),
        "Uncommitted text\n"
    );
    assert_eq!(load_pending(&repo).unwrap(), Some(plan));
}

#[test]
fn conflicts_keep_both_commits_and_cannot_be_replaced_by_a_new_plan() {
    let (folder, repo, base) = fixture();
    let local = commit(&repo, Some(base), &[("note.md", "Local version\n")]);
    let remote = commit(&repo, Some(base), &[("note.md", "Remote version\n")]);
    checkout_local(&repo, local);
    repo.reference("refs/remotes/origin/main", remote, false, "Test fetch")
        .unwrap();

    let plan = prepare_integration(&repo, remote).unwrap().unwrap();
    assert_eq!(
        plan.outcome,
        IntegrationOutcome::Conflicted {
            paths: vec![b"note.md".to_vec()]
        }
    );
    let newer = commit(&repo, Some(remote), &[("note.md", "New remote version\n")]);
    repo.reference("refs/remotes/origin/main", newer, true, "Test fetch")
        .unwrap();
    drop(repo);

    let reopened = Repository::open(folder.path()).unwrap();
    assert_eq!(
        prepare_integration(&reopened, newer).unwrap_err().code(),
        ErrorCode::Exists
    );
    assert_eq!((plan.local, plan.remote), (local, remote));
    for (id, text) in [(local, "Local version\n"), (remote, "Remote version\n")] {
        let tree = reopened.find_commit(id).unwrap().tree().unwrap();
        let entry = tree.get_name("note.md").unwrap();
        assert_eq!(
            reopened.find_blob(entry.id()).unwrap().content(),
            text.as_bytes()
        );
    }
    assert_eq!(
        fs::read_to_string(folder.path().join("note.md")).unwrap(),
        "Local version\n"
    );
    assert_eq!(load_pending(&reopened).unwrap(), Some(plan));
}

#[test]
fn an_already_integrated_commit_leaves_no_pending_record() {
    let (_folder, repo, base) = fixture();
    let local = commit(&repo, Some(base), &[("note.md", "Updated\n")]);
    checkout_local(&repo, local);
    assert_eq!(prepare_integration(&repo, base).unwrap(), None);
    assert_eq!(prepare_integration(&repo, local).unwrap(), None);
    assert_eq!(load_pending(&repo).unwrap(), None);
}
