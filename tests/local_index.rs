use std::fs;
use std::path::{Path, PathBuf};

use embrace_notes::application::editing::CheckpointStore;
use embrace_notes::application::search::{Query, SearchField};
use embrace_notes::infrastructure::filesystem::Notebook;

fn paths(notebook: &Notebook, field: SearchField, text: &str) -> Vec<PathBuf> {
    notebook
        .search(&Query::new(field, text).unwrap())
        .unwrap()
        .hits
        .into_iter()
        .map(|hit| hit.path)
        .collect()
}

#[test]
fn shared_index_refreshes_search_and_backlinks_across_local_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("work")).unwrap();
    fs::write(root.join("Index.md"), "[Note](work/Note.md)").unwrap();
    fs::write(root.join("work/Note.md"), "Alpha").unwrap();
    let mut book = Notebook::open(root).unwrap();

    assert_eq!(
        book.backlinks(Path::new("work/Note.md")).unwrap(),
        [Path::new("Index.md")]
    );
    assert_eq!(
        paths(&book, SearchField::Content, "alpha"),
        [Path::new("work/Note.md")]
    );

    book.open_relative(Path::new("work/Note.md"))
        .unwrap()
        .replace(&["Beta [Home](../Index.md)".into()])
        .unwrap();
    assert!(
        paths(&book, SearchField::Content, "alpha").is_empty(),
        "the saved content must replace the indexed version"
    );
    assert_eq!(
        paths(&book, SearchField::Content, "beta"),
        [Path::new("work/Note.md")]
    );
    assert_eq!(
        book.backlinks(Path::new("Index.md")).unwrap(),
        [Path::new("work/Note.md")]
    );

    fs::write(root.join("work/Note.md"), "Gamma").unwrap();
    assert_eq!(
        paths(&book, SearchField::Content, "gamma"),
        [Path::new("work/Note.md")]
    );
    assert!(paths(&book, SearchField::Content, "beta").is_empty());

    book.enter("work").unwrap();
    book.move_note("Note.md", Path::new("work/Renamed.md"))
        .unwrap();
    assert_eq!(
        book.backlinks(Path::new("work/Renamed.md")).unwrap(),
        [Path::new("Index.md")]
    );
    assert!(
        book.backlinks(Path::new("work/Note.md"))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        paths(&book, SearchField::Content, "gamma"),
        [Path::new("work/Renamed.md")]
    );

    book.to_root();
    book.delete_note("Index.md").unwrap();
    assert!(
        book.backlinks(Path::new("work/Renamed.md"))
            .unwrap()
            .is_empty()
    );
    assert!(paths(&book, SearchField::Title, "Index").is_empty());
}

#[cfg(unix)]
#[test]
fn shared_index_ignores_reserved_entries_and_recovers_unreadable_notes() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in [".git", ".embrace-history", ".embrace-trash", "work"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    for path in [".git/A.md", ".embrace-history/B.md", ".embrace-trash/C.md"] {
        fs::write(root.join(path), "Hidden").unwrap();
    }
    fs::write(root.join("work/Visible.md"), "Visible").unwrap();
    fs::write(outside.path().join("Outside.md"), "Visible").unwrap();
    std::os::unix::fs::symlink(outside.path().join("Outside.md"), root.join("Link.md")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("linked")).unwrap();
    fs::write(root.join("binary.md"), [0xff]).unwrap();

    let book = Notebook::open(root).unwrap();
    assert!(paths(&book, SearchField::Title, "Hidden").is_empty());
    assert!(paths(&book, SearchField::Content, "Hidden").is_empty());
    assert_eq!(
        paths(&book, SearchField::Content, "visible"),
        [Path::new("work/Visible.md")]
    );
    let content = book
        .search(&Query::new(SearchField::Content, "visible").unwrap())
        .unwrap();
    assert_eq!(content.skipped, 1);

    fs::write(root.join("binary.md"), "Now visible").unwrap();
    let content = book
        .search(&Query::new(SearchField::Content, "visible").unwrap())
        .unwrap();
    assert_eq!(content.skipped, 0);
    assert_eq!(
        content
            .hits
            .into_iter()
            .map(|hit| hit.path)
            .collect::<Vec<_>>(),
        [PathBuf::from("binary.md"), PathBuf::from("work/Visible.md")]
    );
}
