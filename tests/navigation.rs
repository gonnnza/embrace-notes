use std::fs;
use std::path::Path;

use embrace_notes::application::editing::CheckpointStore;
use embrace_notes::infrastructure::filesystem::{Entry, Notebook};

#[test]
fn navigation_scopes_reading_and_creation_to_the_selected_folder() {
    let root = tempfile::tempdir().unwrap();
    let nested = root.path().join("work/meetings");
    fs::create_dir_all(&nested).unwrap();
    fs::write(root.path().join("Ideas.md"), "Personal").unwrap();
    fs::write(nested.join("Ideas.md"), "Work").unwrap();
    fs::write(nested.join("report.txt"), "Ignored").unwrap();
    fs::create_dir(root.path().join(".git")).unwrap();
    let mut notebook = Notebook::open(root.path()).unwrap();
    assert_eq!(
        notebook.list().unwrap(),
        [Entry::Folder("work".into()), Entry::Note("Ideas.md".into())]
    );
    notebook.enter("work").unwrap();
    assert_eq!(
        notebook.enter("meetings").unwrap(),
        [Entry::Note("Ideas.md".into())]
    );
    assert_eq!(notebook.current(), Path::new("work/meetings"));
    assert_eq!(notebook.note("Ideas.md", false).unwrap().lines(), ["Work"]);
    let mut new_note = notebook.note("Agenda.md", true).unwrap();
    assert!(!nested.join("Agenda.md").exists());
    new_note.replace(&["Monday".into()]).unwrap();
    assert_eq!(
        fs::read_to_string(nested.join("Agenda.md")).unwrap(),
        "Monday"
    );
    notebook.up().unwrap();
    notebook.up().unwrap();
    notebook.up().unwrap();
    assert_eq!(notebook.current(), Path::new(""));
    assert_eq!(
        notebook.note("Ideas.md", false).unwrap().lines(),
        ["Personal"]
    );
}

#[test]
fn failed_navigation_keeps_the_current_folder() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("empty")).unwrap();
    let mut notebook = Notebook::open(root.path()).unwrap();
    assert!(notebook.enter("empty").unwrap().is_empty());
    for invalid in ["..", "/tmp", "missing", "../empty", ".git"] {
        assert!(notebook.enter(invalid).is_err());
        assert_eq!(notebook.current(), Path::new("empty"));
    }
}

#[cfg(unix)]
#[test]
fn directory_replaced_by_a_symlink_cannot_redirect_a_save() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let subdir = root.path().join("work");
    fs::create_dir(&subdir).unwrap();
    let mut notebook = Notebook::open(root.path()).unwrap();
    notebook.enter("work").unwrap();
    let mut draft = notebook.note("New.md", true).unwrap();
    fs::remove_dir(&subdir).unwrap();
    std::os::unix::fs::symlink(outside.path(), &subdir).unwrap();
    assert!(draft.replace(&["Draft".into()]).is_err());
    assert!(!outside.path().join("New.md").exists());
    assert!(notebook.up().unwrap().is_empty());
    assert!(notebook.enter("work").is_err());
}
