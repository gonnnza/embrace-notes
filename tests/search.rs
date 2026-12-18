use std::fs;
use std::path::Path;

use embrace_notes::application::editing::CheckpointStore;
use embrace_notes::application::search::{Query, SearchField};
use embrace_notes::infrastructure::filesystem::Notebook;

#[test]
fn title_search_distinguishes_homonyms_without_matching_folder_or_body() {
    let root = tempfile::tempdir().unwrap();
    for folder in ["personal", "work", "Ideas"] {
        fs::create_dir(root.path().join(folder)).unwrap();
    }
    fs::write(root.path().join("personal/Ideas.md"), "Home").unwrap();
    fs::write(root.path().join("work/Ideas.md"), "Office").unwrap();
    fs::write(root.path().join("Ideas/Other.md"), "Ideas").unwrap();
    let mut notebook = Notebook::open(root.path()).unwrap();
    notebook.enter("work").unwrap();
    let query = Query::new(SearchField::Title, "dEA").unwrap();
    let results = notebook.search(&query).unwrap();
    assert_eq!(results.hits.len(), 2);
    assert_eq!(results.hits[0].path, Path::new("personal/Ideas.md"));
    assert_eq!(results.hits[1].path, Path::new("work/Ideas.md"));
    assert_eq!(
        notebook.open_result(&results.hits[0]).unwrap().lines(),
        ["Home"]
    );
    assert_eq!(notebook.current(), Path::new("work"));
}

#[test]
fn content_search_reads_saved_lines_across_folders_and_refreshes_after_save() {
    let root = tempfile::tempdir().unwrap();
    for folder in ["deep", "deep/nested", ".git"] {
        fs::create_dir(root.path().join(folder)).unwrap();
    }
    fs::write(
        root.path().join("deep/nested/A.md"),
        "One\nÁrbol\nOtro árbol",
    )
    .unwrap();
    fs::write(root.path().join("B.md"), "Un árbol").unwrap();
    fs::write(root.path().join("Árbol.md"), "No match").unwrap();
    fs::write(root.path().join(".git/hidden.md"), "Árbol").unwrap();
    fs::write(root.path().join("binary.md"), [0xff]).unwrap();
    let notebook = Notebook::open(root.path()).unwrap();
    let query = Query::new(SearchField::Content, "ÁRBOL").unwrap();
    let results = notebook.search(&query).unwrap();
    assert_eq!(results.skipped, 1);
    assert_eq!(results.hits.len(), 3);
    assert_eq!(results.hits[1].path, Path::new("deep/nested/A.md"));
    assert_eq!(results.hits[1].line, Some((1, "Árbol".into())));
    assert_eq!(results.hits[2].line, Some((2, "Otro árbol".into())));
    let mut file = notebook.open_result(&results.hits[1]).unwrap();
    file.replace(&["No match".into()]).unwrap();
    assert_eq!(notebook.search(&query).unwrap().hits.len(), 1);
    assert!(Query::new(SearchField::Content, "  ").is_none());
    let absent = Query::new(SearchField::Content, "missing").unwrap();
    assert!(notebook.search(&absent).unwrap().hits.is_empty());
}
