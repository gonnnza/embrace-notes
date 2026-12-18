use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::filesystem::{check_directory, read_note, valid_folder, valid_name};
use crate::application::search::{Query, SearchField, SearchHit, SearchResults};
use crate::domain::links::link_targets;

// Some filesystems update timestamps with a coarse clock. Re-read recently
// modified files even when their metadata still matches so external edits are
// never hidden by the in-memory index.
const RECENT_WRITE_WINDOW: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    ctime: i64,
    #[cfg(unix)]
    ctime_nsec: i64,
}

impl Stamp {
    fn from(metadata: &Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;

        Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            #[cfg(unix)]
            dev: metadata.dev(),
            #[cfg(unix)]
            ino: metadata.ino(),
            #[cfg(unix)]
            ctime: metadata.ctime(),
            #[cfg(unix)]
            ctime_nsec: metadata.ctime_nsec(),
        }
    }

    fn recently_modified(&self) -> bool {
        self.modified.is_none_or(|modified| {
            modified
                .elapsed()
                .map_or(true, |age| age <= RECENT_WRITE_WINDOW)
        })
    }
}

struct IndexedNote {
    stamp: Stamp,
    name: String,
    content: Option<String>,
    links: Vec<PathBuf>,
}

impl IndexedNote {
    fn new(path: &Path, content: Option<String>, stamp: Stamp) -> Self {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let links = content
            .as_deref()
            .map(|text| link_targets(text, path))
            .unwrap_or_default();
        Self {
            stamp,
            name,
            content,
            links,
        }
    }
}

/// Reconstructible in-memory index of saved titles, contents and resolved links.
#[derive(Default)]
pub struct NoteIndex {
    notes: BTreeMap<PathBuf, IndexedNote>,
    skipped_folders: usize,
}

impl NoteIndex {
    /// Reconcile the index with the saved notes without touching the network.
    pub fn refresh(&mut self, root: &Path) -> io::Result<()> {
        let mut seen = BTreeMap::new();
        let mut folders = vec![PathBuf::new()];
        let mut skipped_folders = 0;
        while let Some(folder) = folders.pop() {
            match entries(root, &folder) {
                Ok((children, notes)) => {
                    folders.extend(children);
                    seen.extend(notes);
                }
                Err(error) if folder.as_os_str().is_empty() => return Err(error),
                Err(_) => skipped_folders += 1,
            }
        }

        for (path, stamp) in &seen {
            let unchanged = self.notes.get(path).is_some_and(|note| {
                note.stamp == *stamp && note.content.is_some() && !stamp.recently_modified()
            });
            let unchanged_unreadable = self.notes.get(path).is_some_and(|note| {
                note.stamp == *stamp && note.content.is_none() && !stamp.recently_modified()
            });
            if unchanged || unchanged_unreadable {
                continue;
            }
            let previous = self.notes.remove(path);
            let content = read_note(&root.join(path)).ok();
            if let Some(previous) = previous
                && previous.content == content
            {
                self.notes.insert(
                    path.clone(),
                    IndexedNote {
                        stamp: stamp.clone(),
                        ..previous
                    },
                );
            } else {
                self.notes
                    .insert(path.clone(), IndexedNote::new(path, content, stamp.clone()));
            }
        }
        self.notes.retain(|path, _| seen.contains_key(path));
        self.skipped_folders = skipped_folders;
        Ok(())
    }

    /// Update one note immediately after Embrace saves it locally.
    pub fn note_saved(&mut self, root: &Path, relative: &Path, text: &str) {
        match fs::symlink_metadata(root.join(relative)) {
            Ok(metadata) => {
                let stamp = Stamp::from(&metadata);
                self.notes.insert(
                    relative.to_path_buf(),
                    IndexedNote::new(relative, Some(text.to_owned()), stamp),
                );
            }
            Err(_) => {
                self.notes.remove(relative);
            }
        }
    }

    /// Drop cached data so the next refresh rebuilds from the saved files.
    pub fn clear(&mut self) {
        self.notes.clear();
        self.skipped_folders = 0;
    }

    pub fn search(&self, query: &Query) -> SearchResults {
        let mut results = SearchResults {
            hits: Vec::new(),
            skipped: self.skipped_folders,
        };
        match query.field() {
            SearchField::Title => {
                for (path, note) in &self.notes {
                    if query.matches_title(&note.name) {
                        results.hits.push(SearchHit {
                            path: path.clone(),
                            line: None,
                        });
                    }
                }
            }
            SearchField::Content => {
                for (path, note) in &self.notes {
                    match &note.content {
                        Some(text) => {
                            results
                                .hits
                                .extend(query.matching_lines(text).map(|line| SearchHit {
                                    path: path.clone(),
                                    line: Some(line),
                                }))
                        }
                        None => results.skipped += 1,
                    }
                }
            }
        }
        results
    }

    pub fn backlinks(&self, target: &Path) -> Vec<PathBuf> {
        self.notes
            .iter()
            .filter(|(source, note)| {
                source.as_path() != target && note.links.iter().any(|link| link == target)
            })
            .map(|(source, _)| source.clone())
            .collect()
    }
}

fn entries(root: &Path, relative: &Path) -> io::Result<(Vec<PathBuf>, BTreeMap<PathBuf, Stamp>)> {
    let directory = root.join(relative);
    check_directory(&directory)?;
    let mut folders = Vec::new();
    let mut notes = BTreeMap::new();
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let kind = entry.file_type()?;
        if kind.is_dir() && valid_folder(&name) {
            folders.push(relative.join(name));
        } else if kind.is_file()
            && valid_name(&name)
            && let Ok(metadata) = entry.metadata()
        {
            notes.insert(relative.join(name), Stamp::from(&metadata));
        }
    }
    Ok((folders, notes))
}
