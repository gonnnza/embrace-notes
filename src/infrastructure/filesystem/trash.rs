use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use rustix::fs::{CWD, RenameFlags, renameat_with};

use super::{Notebook, check_directory, read_note, valid_folder, valid_name};

pub(super) const DIRECTORY: &str = ".embrace-trash";

#[derive(Debug)]
pub struct TrashedNote {
    id: String,
    original: PathBuf,
}

impl TrashedNote {
    pub fn original(&self) -> &Path {
        &self.original
    }
}

impl Notebook {
    /// Move the selected file only after the caller confirms the action.
    pub fn trash_note(&self, name: &str) -> io::Result<()> {
        if !valid_name(name) {
            return Err(io::Error::other("Nombre de nota no válido"));
        }
        let relative = self.current.join(name);
        let source = self.root.join(&relative);
        check_directory(source.parent().unwrap())?;
        if !source.symlink_metadata()?.is_file() {
            return Err(io::Error::other("Solo se pueden eliminar notas"));
        }
        let trash = self.root.join(DIRECTORY);
        ensure_directory(&trash)?;
        let entry = tempfile::Builder::new().prefix("note-").tempdir_in(trash)?;
        let mut metadata = fs::File::create_new(entry.path().join("original"))?;
        metadata.write_all(relative.as_os_str().as_encoded_bytes())?;
        metadata.sync_all()?;
        // Never leave a deleted note under a temporary directory's cleanup guard.
        let entry = entry.keep();
        renameat_with(
            CWD,
            &source,
            CWD,
            entry.join("content"),
            RenameFlags::NOREPLACE,
        )?;
        Ok(())
    }

    pub fn trash_entries(&self) -> io::Result<Vec<TrashedNote>> {
        let trash = self.root.join(DIRECTORY);
        match check_directory(&trash) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            result => result?,
        }
        let mut notes = Vec::new();
        for entry in fs::read_dir(trash)? {
            let entry = entry?;
            let Ok(id) = entry.file_name().into_string() else {
                continue;
            };
            if !id.starts_with("note-") || !entry.file_type()?.is_dir() {
                continue;
            }
            let path = entry.path();
            check_directory(&path)?;
            if !path
                .join("content")
                .symlink_metadata()
                .is_ok_and(|m| m.is_file())
            {
                continue;
            }
            let original = PathBuf::from(read_note(&path.join("original"))?);
            if valid_original(&original) {
                notes.push(TrashedNote { id, original });
            }
        }
        notes.sort_by(|a, b| (&a.original, &a.id).cmp(&(&b.original, &b.id)));
        Ok(notes)
    }

    pub fn restore_note(&self, note: &TrashedNote) -> io::Result<()> {
        let entry = self.root.join(DIRECTORY).join(&note.id);
        check_directory(&entry)?;
        let source = entry.join("content");
        if !source.symlink_metadata()?.is_file()
            || Path::new(&read_note(&entry.join("original"))?) != note.original
        {
            return Err(io::Error::other("La entrada de la papelera cambió"));
        }
        let mut parent = self.root.clone();
        check_directory(&parent)?;
        for part in note.original.parent().unwrap().components() {
            parent.push(part);
            ensure_directory(&parent)?;
        }
        let target = self.root.join(&note.original);
        renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE).map_err(io::Error::from)?;
        // The content has already been restored. Clean up only our own metadata.
        let _ = fs::remove_file(entry.join("original"));
        let _ = fs::remove_dir(entry);
        Ok(())
    }
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => check_directory(path),
        other => other,
    }
}

fn valid_original(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    valid_name(name) && parent.components().all(|part| {
        matches!(part, Component::Normal(name) if name.to_str().is_some_and(valid_folder))
    })
}
