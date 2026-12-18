use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use embrace_notes::application::editing::CheckpointStore;
use embrace_notes::infrastructure::filesystem::{Entry, Notebook};

#[test]
fn create_and_rename_a_folder_locally_without_breaking_links() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let mut notebook = Notebook::open(dir).unwrap();
    notebook.create_folder("Projects").unwrap();
    notebook.enter("Projects").unwrap();
    notebook.create_folder("work").unwrap();
    notebook.enter("work").unwrap();
    notebook.create_folder("deep").unwrap();
    notebook.up().unwrap();
    let external = "[Work](Projects/work/deep/Ideas.md) [Personal](Ideas.md)\r\n";
    fs::write(dir.join("Home.md"), external).unwrap();
    fs::write(dir.join("Ideas.md"), "Personal").unwrap();
    fs::write(
        dir.join("Projects/work/Index.md"),
        "[Inside](deep/Ideas.md)",
    )
    .unwrap();
    fs::write(
        dir.join("Projects/work/deep/Ideas.md"),
        "[Index](../../work/Index.md) [Home](../../../Home.md)",
    )
    .unwrap();

    notebook.rename_folder("work", "Plan anual").unwrap();
    assert_eq!(notebook.current(), Path::new("Projects"));
    assert_eq!(
        notebook.list().unwrap(),
        [Entry::Folder("Plan anual".into())]
    );
    assert!(!dir.join("Projects/work").exists());
    assert_eq!(
        fs::read_to_string(dir.join("Home.md")).unwrap(),
        "[Work](Projects/Plan%20anual/deep/Ideas.md) [Personal](Ideas.md)\r\n"
    );
    assert_eq!(
        notebook
            .open_relative(Path::new("Projects/Plan anual/Index.md"))
            .unwrap()
            .lines(),
        ["[Inside](deep/Ideas.md)"]
    );
    assert_eq!(
        notebook
            .open_relative(Path::new("Projects/Plan anual/deep/Ideas.md"))
            .unwrap()
            .lines(),
        ["[Index](../Index.md) [Home](../../../Home.md)"]
    );
    for folder in ["", "Projects", "Projects/Plan anual/deep"] {
        for entry in fs::read_dir(dir.join(folder)).unwrap() {
            assert!(
                !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".embrace-")
            );
        }
    }
}

#[test]
fn invalid_names_and_occupied_paths_leave_files_intact() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let notebook = Notebook::open(dir).unwrap();
    notebook.create_folder("work").unwrap();
    notebook.create_folder("taken").unwrap();
    fs::write(dir.join("taken.md"), "A note").unwrap();
    fs::write(dir.join("Home.md"), "[Work](work/A.md)").unwrap();
    for name in [
        "",
        "  ",
        ".",
        "..",
        ".git",
        "../outside",
        "a/b",
        "a\\b",
        "\n",
    ] {
        assert_eq!(
            notebook.create_folder(name).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
        assert_eq!(
            notebook.rename_folder("work", name).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
    for name in ["taken", "taken.md"] {
        assert_eq!(
            notebook.create_folder(name).unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );
        assert_eq!(
            notebook.rename_folder("work", name).unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );
    }
    assert!(dir.join("taken").is_dir());
    assert!(dir.join("work").is_dir());
    assert_eq!(
        fs::read_to_string(dir.join("Home.md")).unwrap(),
        "[Work](work/A.md)"
    );
}

#[test]
fn an_unwritable_link_aborts_the_rename_without_partial_edits() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let notebook = Notebook::open(dir).unwrap();
    notebook.create_folder("old").unwrap();
    fs::write(dir.join("A.md"), "[link](old/Note.md)").unwrap();
    let readonly = dir.join("Z.md");
    fs::write(&readonly, "[link](old/Note.md)").unwrap();
    let mut permissions = readonly.metadata().unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&readonly, permissions).unwrap();
    assert_eq!(
        notebook.rename_folder("old", "new").unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    assert!(dir.join("old").is_dir());
    assert!(!dir.join("new").exists());
    assert_eq!(
        fs::read_to_string(dir.join("A.md")).unwrap(),
        "[link](old/Note.md)"
    );
    assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
}
