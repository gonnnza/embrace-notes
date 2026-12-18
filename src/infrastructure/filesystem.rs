use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::application::editing::CheckpointStore;

pub struct Notebook(PathBuf);

impl Notebook {
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::other("Se esperaba una carpeta de notas"));
        }
        Ok(Self(root))
    }

    pub fn list(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Ok(name) = entry.file_name().into_string()
                && valid_name(&name)
            {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn note(&self, name: &str, create: bool) -> io::Result<NoteFile> {
        if !valid_name(name) {
            return Err(io::Error::other("Nombre de nota no válido"));
        }
        let path = self.0.join(name);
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
            path,
            original,
            lines,
        })
    }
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
        let mut temp = NamedTempFile::new_in(self.path.parent().unwrap())?;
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
            temp.persist(&self.path)?;
        } else {
            temp.persist_noclobber(&self.path)?;
        }
        self.original = Some(text);
        self.lines = draft.to_vec();
        Ok(())
    }
}
