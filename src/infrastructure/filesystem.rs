mod backlinks;
mod history;
pub use history::Version;
mod trash;
pub use trash::TrashedNote;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use tempfile::NamedTempFile;

use super::outgoing::Outgoing;
use crate::application::editing::CheckpointStore;
use crate::application::search::{Query, SearchField, SearchHit, SearchResults};
use crate::application::sync::{SavedChanges, SyncStatus};

mod folders;

pub struct Notebook {
    root: PathBuf,
    current: PathBuf,
    outgoing: Rc<Outgoing>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Entry {
    Folder(String),
    Note(String),
}

impl Notebook {
    pub fn open_default() -> io::Result<Self> {
        Self::open(&Self::default_root()?)
    }

    pub fn default_root() -> io::Result<PathBuf> {
        let home = std::env::home_dir()
            .ok_or_else(|| io::Error::other("No se encontró la carpeta personal"))?;
        let root = home.join("Documentos").join("EmbraceNotes");
        fs::create_dir_all(&root).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("No se pudo crear {}: {error}", root.display()),
            )
        })?;
        Ok(root)
    }

    pub fn open(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::other("Se esperaba una carpeta de notas"));
        }
        Ok(Self {
            outgoing: Rc::new(Outgoing::open(&root)),
            root,
            current: PathBuf::new(),
        })
    }

    pub fn current(&self) -> &Path {
        &self.current
    }

    pub fn to_root(&mut self) {
        self.current.clear();
    }

    pub fn sync_status(&self) -> SyncStatus {
        self.outgoing.status()
    }

    /// Retry the durable outgoing queue without reading or saving any editor buffer.
    pub fn retry_sync(&self) -> bool {
        self.outgoing.retry()
    }

    pub fn receive(&self) -> bool {
        self.outgoing.receive()
    }

    pub fn poll_sync(&self) {
        self.outgoing.tick();
    }

    pub fn apply_received(&self) -> io::Result<()> {
        self.outgoing.apply(&self.root, None)
    }

    pub fn incoming_affects(&self, path: &Path) -> io::Result<bool> {
        self.outgoing.incoming_affects(&self.root, path)
    }

    pub fn conflicts(&self) -> io::Result<Vec<crate::application::sync::Conflict>> {
        self.outgoing.conflicts(&self.root)
    }

    pub fn resolve(&self, resolutions: &[(PathBuf, Option<String>)]) -> io::Result<()> {
        self.outgoing.apply(&self.root, Some(resolutions))
    }

    pub fn linked_account(&self) -> Option<String> {
        super::github::linked_account(&self.root)
    }

    pub fn enter(&mut self, folder: &str) -> io::Result<Vec<Entry>> {
        if !valid_folder(folder) {
            return Err(io::Error::other("Carpeta no válida"));
        }
        let next = self.current.join(folder);
        let entries = self.entries_at(&next)?;
        self.current = next;
        Ok(entries)
    }

    pub fn up(&mut self) -> io::Result<Vec<Entry>> {
        let parent = self.current.parent().unwrap_or(Path::new(""));
        let entries = self.entries_at(parent)?;
        self.current.pop();
        Ok(entries)
    }

    pub fn list(&self) -> io::Result<Vec<Entry>> {
        self.entries_at(&self.current)
    }

    /// Search the saved notes from the root, independently of the visible folder.
    pub fn search(&self, query: &Query) -> io::Result<SearchResults> {
        let mut results = SearchResults::default();
        let mut folders = vec![PathBuf::new()];
        while let Some(folder) = folders.pop() {
            let entries = match self.entries_at(&folder) {
                Ok(entries) => entries,
                Err(error) if folder.as_os_str().is_empty() => return Err(error),
                Err(_) => {
                    results.skipped += 1;
                    continue;
                }
            };
            for entry in entries {
                match entry {
                    Entry::Folder(name) => folders.push(folder.join(name)),
                    Entry::Note(name) if query.field() == SearchField::Title => {
                        if query.matches_title(&name) {
                            results.hits.push(SearchHit {
                                path: folder.join(name),
                                line: None,
                            });
                        }
                    }
                    Entry::Note(name) => {
                        let path = folder.join(name);
                        match read_note(&self.root.join(&path)) {
                            Ok(text) => {
                                results.hits.extend(query.matching_lines(&text).map(|line| {
                                    SearchHit {
                                        path: path.clone(),
                                        line: Some(line),
                                    }
                                }))
                            }
                            Err(_) => results.skipped += 1,
                        }
                    }
                }
            }
        }
        results.hits.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(results)
    }

    pub fn open_result(&self, hit: &SearchHit) -> io::Result<NoteFile> {
        self.open_relative(&hit.path)
    }

    pub fn open_relative(&self, path: &Path) -> io::Result<NoteFile> {
        let invalid = || io::Error::other("Ruta de nota no válida");
        let folder = path.parent().ok_or_else(invalid)?;
        for component in folder.components() {
            if !matches!(component, std::path::Component::Normal(part)
                if part.to_str().is_some_and(valid_folder))
            {
                return Err(invalid());
            }
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(invalid)?;
        self.note_at(folder, name, false)
    }

    fn entries_at(&self, relative: &Path) -> io::Result<Vec<Entry>> {
        let path = self.root.join(relative);
        check_directory(&path)?;
        let mut entries = Vec::new();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let kind = entry.file_type()?;
            if kind.is_dir() && valid_folder(&name) {
                entries.push(Entry::Folder(name));
            } else if kind.is_file() && valid_name(&name) {
                entries.push(Entry::Note(name));
            }
        }
        entries.sort();
        Ok(entries)
    }

    pub fn note(&self, name: &str, create: bool) -> io::Result<NoteFile> {
        self.note_at(&self.current, name, create)
    }

    fn note_at(&self, folder: &Path, name: &str, create: bool) -> io::Result<NoteFile> {
        if !valid_name(name) {
            return Err(io::Error::other("Nombre de nota no válido"));
        }
        let directory = self.root.join(folder);
        check_directory(&directory)?;
        let path = directory.join(name);
        let original = if create {
            match path.symlink_metadata() {
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
                Ok(_) => return Err(io::Error::other("Ya existe una nota con ese nombre")),
            }
        } else {
            Some(read_note(&path)?)
        };
        let text = original.as_deref().unwrap_or_default();
        let lines = text
            .replace("\r\n", "\n")
            .split('\n')
            .map(str::to_owned)
            .collect();
        Ok(NoteFile {
            root: self.root.clone(),
            outgoing: self.outgoing.clone(),
            relative: folder.join(name),
            path,
            original,
            lines,
        })
    }
}

fn valid_folder(name: &str) -> bool {
    !matches!(
        name,
        "" | "." | ".." | ".git" | ".embrace-history" | trash::DIRECTORY
    ) && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

pub(super) fn valid_note_path(path: &Path) -> bool {
    let Some(path) = path.to_str() else {
        return false;
    };
    let mut parts = path.rsplit('/');
    parts.next().is_some_and(valid_name) && parts.all(valid_folder)
}

pub(super) fn check_directory(path: &Path) -> io::Result<()> {
    if path.canonicalize()? != path || !path.is_dir() {
        return Err(io::Error::other(
            "La carpeta cambió o ya no está disponible",
        ));
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    name.ends_with(".md")
        && !name.trim_end_matches(".md").trim().is_empty()
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

fn read_note(path: &Path) -> io::Result<String> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::other("La ruta no es un archivo regular"));
    }
    fs::read_to_string(path)
}

pub struct NoteFile {
    root: PathBuf,
    outgoing: Rc<dyn SavedChanges>,
    relative: PathBuf,
    path: PathBuf,
    original: Option<String>,
    lines: Vec<String>,
}

impl CheckpointStore for NoteFile {
    fn lines(&self) -> &[String] {
        &self.lines
    }

    fn replace(&mut self, draft: &[String]) -> io::Result<()> {
        let newline = if self.original.as_ref().is_some_and(|s| s.contains("\r\n")) {
            "\r\n"
        } else {
            "\n"
        };
        let text = draft.join(newline);
        let directory = self.path.parent().unwrap();
        check_directory(directory)?;
        let mut temp = NamedTempFile::new_in(directory)?;
        temp.write_all(text.as_bytes())?;
        temp.as_file().sync_all()?;
        if let Some(original) = &self.original {
            if read_note(&self.path)? != *original {
                return Err(io::Error::other(
                    "La nota cambió en disco; se conserva tu borrador",
                ));
            }
            let permissions = self.path.metadata()?.permissions();
            if permissions.readonly() {
                return Err(io::Error::other("La nota es de solo lectura"));
            }
            temp.as_file().set_permissions(permissions)?;
            if original != &text {
                history::archive(&self.root, &self.relative, original)?;
                if read_note(&self.path)? != *original {
                    return Err(io::Error::other("La nota cambió mientras se guardaba"));
                }
            }
            temp.persist(&self.path)?;
        } else {
            temp.persist_noclobber(&self.path)?;
        }
        self.outgoing.saved(&self.relative, text.as_bytes());
        self.original = Some(text);
        self.lines = draft.to_vec();
        Ok(())
    }
}
