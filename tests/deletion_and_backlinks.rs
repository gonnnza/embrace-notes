use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use embrace_notes::application::search::{Query, SearchField};
use embrace_notes::infrastructure::filesystem::Notebook;

#[test]
fn deletion_removes_the_file_without_creating_a_trash_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("work/notes");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("Ideas.md");
    fs::write(&file, "El árbol\r\n\r\n").unwrap();
    {
        let mut book = Notebook::open(root).unwrap();
        book.enter("work").unwrap();
        book.enter("notes").unwrap();
        book.delete_note("Ideas.md").unwrap();
        assert!(book.list().unwrap().is_empty());
        assert_eq!(
            book.delete_note("Ideas.md").unwrap_err().kind(),
            ErrorKind::NotFound
        );
    }
    assert!(!file.exists());
    assert!(!root.join(".embrace-trash").exists());
    let book = Notebook::open(root).unwrap();
    let results = book
        .search(&Query::new(SearchField::Title, "Ideas").unwrap())
        .unwrap();
    assert!(results.hits.is_empty());
}

#[test]
fn opening_and_deleting_notes_leaves_legacy_trash_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let legacy = root.join(".embrace-trash/note-old");
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("content"), "Old note").unwrap();
    fs::write(root.join("Ideas.md"), "New note").unwrap();
    let mut book = Notebook::open(root).unwrap();
    assert!(book.enter(".embrace-trash").is_err());
    book.delete_note("Ideas.md").unwrap();
    assert_eq!(
        fs::read_to_string(legacy.join("content")).unwrap(),
        "Old note"
    );
}

#[cfg(unix)]
#[test]
fn deletion_rejects_directories_symlinks_and_escaping_paths() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut book = Notebook::open(root).unwrap();
    fs::create_dir(root.join("work")).unwrap();
    book.enter("work").unwrap();
    let external_file = outside.path().join("A.md");
    fs::write(&external_file, "External").unwrap();
    fs::write(root.join("A.md"), "Parent note").unwrap();
    fs::create_dir(root.join("work/Folder.md")).unwrap();
    std::os::unix::fs::symlink(&external_file, root.join("work/A.md")).unwrap();
    assert!(book.delete_note("../A.md").is_err());
    assert!(book.delete_note("A.md").is_err());
    assert!(book.delete_note("Folder.md").is_err());
    assert!(root.join("work/A.md").is_symlink());
    assert!(root.join("work/Folder.md").is_dir());
    assert_eq!(
        fs::read_to_string(root.join("A.md")).unwrap(),
        "Parent note"
    );
    fs::rename(root.join("work"), root.join("original")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("work")).unwrap();
    assert!(book.delete_note("A.md").is_err());
    assert_eq!(fs::read_to_string(external_file).unwrap(), "External");
}

#[test]
fn backlinks_are_unique_relative_and_refreshed_after_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["work", "personal", "daily"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    let target = Path::new("work/Ideas del día.md");
    fs::write(root.join(target), "[Self](Ideas%20del%20d%C3%ADa.md)").unwrap();
    fs::write(root.join("personal/Ideas del día.md"), "Other").unwrap();
    fs::write(
        root.join("Index.md"),
        "[Work](work/Ideas%20del%20d%C3%ADa.md#plan)\n[Again](<work/Ideas del día.md>)",
    )
    .unwrap();
    fs::write(
        root.join("daily/Index.md"),
        "[Link][work]\n\n[work]: <../work/Ideas del día.md>",
    )
    .unwrap();
    fs::write(root.join("Other.md"), "[Other](<personal/Ideas del día.md>)\nIdeas del día\n`[Code](<work/Ideas del día.md>)`\n![Image](<work/Ideas del día.md>)").unwrap();
    let mut book = Notebook::open(root).unwrap();
    book.enter("daily").unwrap();
    let sources = book.backlinks(target).unwrap();
    assert_eq!(
        sources,
        [Path::new("Index.md"), Path::new("daily/Index.md")]
    );
    assert!(book.open_relative(&sources[0]).is_ok());
    book.delete_note("Index.md").unwrap();
    assert_eq!(book.backlinks(target).unwrap(), [Path::new("Index.md")]);
    assert!(book.backlinks(Path::new("Other.md")).unwrap().is_empty());
}
