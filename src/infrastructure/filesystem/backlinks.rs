use std::io;
use std::path::{Path, PathBuf};

use super::{Entry, Notebook, read_note};
use crate::domain::links::links_to;

impl Notebook {
    /// Resolve saved references on demand so moves, restores and edits are visible immediately.
    pub fn backlinks(&self, target: &Path) -> io::Result<Vec<PathBuf>> {
        let mut sources = Vec::new();
        let mut folders = vec![PathBuf::new()];
        while let Some(folder) = folders.pop() {
            for entry in self.entries_at(&folder)? {
                match entry {
                    Entry::Folder(name) => folders.push(folder.join(name)),
                    Entry::Note(name) => {
                        let source = folder.join(name);
                        if source != target
                            && let Ok(text) = read_note(&self.root.join(&source))
                            && links_to(&text, &source, target)
                        {
                            sources.push(source);
                        }
                    }
                }
            }
        }
        sources.sort();
        Ok(sources)
    }
}
