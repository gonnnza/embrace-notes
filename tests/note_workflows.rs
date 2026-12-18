use std::fs;
use std::path::Path;

use embrace_notes::application::editing::CheckpointStore;
use embrace_notes::infrastructure::filesystem::Notebook;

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
