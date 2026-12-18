use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use embrace_notes::application::search::{Query, SearchField};
use embrace_notes::infrastructure::filesystem::Notebook;

#[test]
fn trash_is_persistent_hidden_and_restores_exact_bytes_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("work/notes");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("Ideas.md");
    let original = "El árbol\r\n\r\n";
    fs::write(&file, original).unwrap();
    {
        let mut book = Notebook::open(root).unwrap();
        book.enter("work").unwrap();
        book.enter("notes").unwrap();
        book.trash_note("Ideas.md").unwrap();
        assert!(!file.exists());
    }
    let mut book = Notebook::open(root).unwrap();
    assert!(book.enter(".embrace-trash").is_err());
    assert!(book.trash_note("../outside.md").is_err());
    let results = book
        .search(&Query::new(SearchField::Title, "Ideas").unwrap())
        .unwrap();
    assert!(results.hits.is_empty());
    let trashed = book.trash_entries().unwrap();
    assert_eq!(trashed.len(), 1);
    assert_eq!(trashed[0].original(), Path::new("work/notes/Ideas.md"));
    fs::write(&file, "New").unwrap();
    assert_eq!(
        book.restore_note(&trashed[0]).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "New");
    assert_eq!(book.trash_entries().unwrap().len(), 1);
    fs::rename(&file, root.join("New.md")).unwrap();
    fs::remove_dir(&folder).unwrap();
    book.restore_note(&trashed[0]).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    assert!(book.trash_entries().unwrap().is_empty());
}

#[test]
fn repeated_deletions_at_the_same_path_keep_independent_versions() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Ideas.md");
    let book = Notebook::open(dir.path()).unwrap();
    for content in ["First", "Second"] {
        fs::write(&file, content).unwrap();
        book.trash_note("Ideas.md").unwrap();
    }
    let entries = book.trash_entries().unwrap();
    assert_eq!(entries.len(), 2);
    let mut versions = Vec::new();
    for entry in entries {
        book.restore_note(&entry).unwrap();
        versions.push(fs::read_to_string(&file).unwrap());
        fs::remove_file(&file).unwrap();
    }
    versions.sort();
    assert_eq!(versions, ["First", "Second"]);
}

#[cfg(unix)]
#[test]
fn trash_rejects_symlinks_and_escaping_paths() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut book = Notebook::open(root).unwrap();
    fs::create_dir(root.join("work")).unwrap();
    book.enter("work").unwrap();
    fs::write(root.join("work/A.md"), "Original").unwrap();
    book.trash_note("A.md").unwrap();
    let entries = book.trash_entries().unwrap();
    fs::remove_dir(root.join("work")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("work")).unwrap();
    assert!(book.restore_note(&entries[0]).is_err());
    assert!(!outside.path().join("A.md").exists());
    let item = fs::read_dir(root.join(".embrace-trash"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    fs::write(item.path().join("original"), "../A.md").unwrap();
    assert!(book.trash_entries().unwrap().is_empty());
}

#[test]
fn backlinks_are_unique_relative_and_refreshed_after_deletion_and_restore() {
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
    book.trash_note("Index.md").unwrap();
    assert_eq!(book.backlinks(target).unwrap(), [Path::new("Index.md")]);
    book.restore_note(&book.trash_entries().unwrap()[0])
        .unwrap();
    assert_eq!(book.backlinks(target).unwrap(), sources);
    assert!(book.backlinks(Path::new("Other.md")).unwrap().is_empty());
}
