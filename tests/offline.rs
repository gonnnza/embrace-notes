use std::fs;
use std::path::Path;

use embrace_notes::application::editing::{
    CheckpointStore, EditorCommand, EditorOutcome, EditorSession,
};
use embrace_notes::application::search::{Query, SearchField};
use embrace_notes::infrastructure::filesystem::{Entry, Notebook};
use git2::{Direction, Repository};

#[test]
fn local_work_survives_an_unavailable_remote_and_restart() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path().join("notes");
    let remote_path = workspace.path().join("origin.git");
    let repo = Repository::init(&root).unwrap();
    Repository::init_bare(&remote_path).unwrap();
    let mut remote = repo
        .remote("origin", remote_path.to_str().unwrap())
        .unwrap();
    fs::rename(&remote_path, workspace.path().join("unavailable.git")).unwrap();
    assert!(remote.connect(Direction::Fetch).is_err());

    fs::create_dir_all(root.join("work/meetings")).unwrap();
    fs::write(root.join("Ideas.md"), "Personal").unwrap();
    let relative = Path::new("work/meetings/Ideas.md");
    {
        let mut notebook = Notebook::open(&root).unwrap();
        assert!(
            notebook
                .list()
                .unwrap()
                .contains(&Entry::Folder("work".into()))
        );
        notebook.enter("work").unwrap();
        notebook.enter("meetings").unwrap();
        let mut session = EditorSession::new(notebook.note("Ideas.md", true).unwrap());
        let draft = ["Meeting".into(), "Revisión del proyecto".into()];
        assert!(session.is_dirty(&draft));
        assert!(!root.join(relative).exists());
        assert_eq!(
            session.handle(EditorCommand::CaptureCheckpoint, &draft),
            EditorOutcome::CheckpointCaptured
        );
        assert!(!session.is_dirty(&draft));
    }

    // An unsuccessful connection after a save must not undo the local work.
    assert!(remote.connect(Direction::Push).is_err());
    let notebook = Notebook::open(&root).unwrap();
    let titles = notebook
        .search(&Query::new(SearchField::Title, "dea").unwrap())
        .unwrap();
    assert_eq!(titles.hits.len(), 2);
    let hit = titles.hits.iter().find(|hit| hit.path == relative).unwrap();
    let mut session = EditorSession::new(notebook.open_result(hit).unwrap());
    assert_eq!(session.checkpoint(), ["Meeting", "Revisión del proyecto"]);
    let edited = ["Meeting".into(), "Revisión completada".into()];
    assert_eq!(
        session.handle(EditorCommand::CaptureCheckpoint, &edited),
        EditorOutcome::CheckpointCaptured
    );
    let matches = notebook
        .search(&Query::new(SearchField::Content, "completada").unwrap())
        .unwrap();
    assert_eq!(matches.hits.len(), 1);
    assert_eq!(matches.hits[0].path, relative);
    assert_eq!(
        notebook.open_result(&matches.hits[0]).unwrap().lines(),
        edited
    );
    assert_eq!(
        fs::read_to_string(root.join("Ideas.md")).unwrap(),
        "Personal"
    );
}
