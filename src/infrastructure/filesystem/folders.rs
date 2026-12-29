use std::fs::{self, Permissions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use rustix::fs::{CWD, RenameFlags, renameat_with};
use tempfile::{Builder, NamedTempFile};

use super::{Entry, Notebook, check_directory, read_note, valid_folder, valid_name};
use crate::domain::links::rewrite_folder_links;

impl Notebook {
    pub fn create_folder(&self, name: &str) -> io::Result<()> {
        let path = self.folder_path(name)?;
        fs::create_dir(path).map_err(folder_error)
    }

    pub fn rename_folder(&self, name: &str, new_name: &str) -> io::Result<()> {
        let source = self.folder_path(name)?;
        self.folder_path(new_name)?;
        check_directory(&source)?;
        if name == new_name {
            return Ok(());
        }
        self.relocate(&self.current.join(name), &self.current.join(new_name), true)
    }

    /// The destination is relative to the notebook root. Its parent must exist.
    pub fn move_note(&self, name: &str, target: &Path) -> io::Result<()> {
        if !valid_name(name) || !super::valid_note_path(target) {
            return Err(io::Error::other(
                "Usá una ruta relativa a la raíz, con extensión .md",
            ));
        }
        let old = self.current.join(name);
        self.open_relative(&old)?;
        if old == target {
            return Ok(());
        }
        self.relocate(&old, target, false)
    }

    fn relocate(&self, old: &Path, new: &Path, folder_move: bool) -> io::Result<()> {
        let source = self.root.join(old);
        let destination = self.root.join(new);
        check_directory(destination.parent().unwrap())?;
        match destination.symlink_metadata() {
            Ok(_) => return Err(name_occupied()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }

        let mut updates = Vec::new();
        let mut folders = vec![PathBuf::new()];
        while let Some(folder) = folders.pop() {
            for entry in self.entries_at(&folder)? {
                match entry {
                    Entry::Folder(name) => folders.push(folder.join(name)),
                    Entry::Note(name) => {
                        let relative = folder.join(name);
                        let path = self.root.join(&relative);
                        check_directory(path.parent().unwrap())?;
                        let original = read_note(&path)?;
                        let updated = rewrite_folder_links(&original, &relative, old, new)
                            .map_err(|error| {
                                io::Error::other(format!("{}: {error}", relative.display()))
                            })?;
                        if let Some(updated) = updated {
                            // Keep backups outside the directory that is about to be renamed.
                            let backup_dir = if path.starts_with(&source) {
                                source.parent().unwrap()
                            } else {
                                path.parent().unwrap()
                            };
                            updates
                                .push(PreparedRewrite::new(&path, original, updated, backup_dir)?);
                        }
                    }
                }
            }
        }
        apply_rewrites(updates, || {
            check_directory(source.parent().unwrap())?;
            check_directory(destination.parent().unwrap())?;
            if folder_move {
                check_directory(&source)?;
            } else if !source.symlink_metadata()?.is_file() {
                return Err(io::Error::other("La nota cambió durante el traslado"));
            }
            rename_no_replace(&source, &destination).map_err(folder_error)
        })?;
        self.reindex_after_change();
        Ok(())
    }

    fn folder_path(&self, name: &str) -> io::Result<PathBuf> {
        if name.trim().is_empty() || !valid_folder(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Nombre de carpeta no válido",
            ));
        }
        let parent = self.root.join(&self.current);
        check_directory(&parent)?;
        Ok(parent.join(name))
    }
}

fn name_occupied() -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Ya existe una entrada con ese nombre",
    )
}

fn folder_error(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::AlreadyExists {
        name_occupied()
    } else {
        error
    }
}

struct PreparedRewrite {
    path: PathBuf,
    original: String,
    updated: String,
    replacement: NamedTempFile,
    backup: NamedTempFile,
}

impl PreparedRewrite {
    fn new(path: &Path, original: String, updated: String, backup_dir: &Path) -> io::Result<Self> {
        let permissions = path.symlink_metadata()?.permissions();
        if permissions.readonly() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("La nota {} es de solo lectura", path.display()),
            ));
        }
        let parent = path.parent().unwrap();
        if parent != backup_dir && !same_device(parent, backup_dir)? {
            return Err(io::Error::other(format!(
                "No se puede respaldar la nota {} en el mismo sistema de archivos",
                path.display()
            )));
        }
        let replacement = stage(parent, ".embrace-links-", &updated, &permissions)?;
        let backup = stage(backup_dir, ".embrace-backup-", &original, &permissions)?;
        Ok(Self {
            path: path.to_owned(),
            original,
            updated,
            replacement,
            backup,
        })
    }

    fn apply(self) -> io::Result<AppliedRewrite> {
        check_unchanged(&self.path, &self.original)?;
        self.replacement.persist(&self.path)?;
        Ok(AppliedRewrite {
            path: self.path,
            updated: self.updated,
            backup: self.backup,
        })
    }
}

struct AppliedRewrite {
    path: PathBuf,
    updated: String,
    backup: NamedTempFile,
}

impl AppliedRewrite {
    fn restore(self) -> Result<(), String> {
        let (backup, error) = match check_unchanged(&self.path, &self.updated) {
            Err(error) => (self.backup, error),
            Ok(()) => match self.backup.persist(&self.path) {
                Ok(_) => return Ok(()),
                Err(error) => (error.file, error.error),
            },
        };
        // Disable automatic deletion even if the original path can no longer be reached.
        let (_, mut backup_path) = backup.into_parts();
        backup_path.disable_cleanup(true);
        Err(format!(
            "No se pudo restaurar {}: {error}. Copia: {}",
            self.path.display(),
            backup_path.display()
        ))
    }
}

fn stage(
    parent: &Path,
    prefix: &str,
    text: &str,
    permissions: &Permissions,
) -> io::Result<NamedTempFile> {
    let mut file = Builder::new().prefix(prefix).tempfile_in(parent)?;
    file.write_all(text.as_bytes())?;
    file.as_file().set_permissions(permissions.clone())?;
    file.as_file().sync_all()?;
    Ok(file)
}

fn check_unchanged(path: &Path, expected: &str) -> io::Result<()> {
    check_directory(path.parent().unwrap())?;
    if read_note(path)? != expected {
        return Err(io::Error::other(format!(
            "La nota {} cambió en disco",
            path.display()
        )));
    }
    Ok(())
}

fn apply_rewrites(
    updates: Vec<PreparedRewrite>,
    rename: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let mut applied = Vec::new();
    let result = (|| {
        for update in updates {
            applied.push(update.apply()?);
        }
        rename()
    })();
    if let Err(error) = result {
        let failures: Vec<_> = applied
            .into_iter()
            .rev()
            .filter_map(|update| update.restore().err())
            .collect();
        if !failures.is_empty() {
            return Err(io::Error::other(format!("{error}. {}", failures.join(" "))));
        }
        return Err(error);
    }
    Ok(())
}

#[cfg(unix)]
fn same_device(a: &Path, b: &Path) -> io::Result<bool> {
    Ok(a.metadata()?.dev() == b.metadata()?.dev())
}

#[cfg(not(unix))]
fn same_device(_a: &Path, _b: &Path) -> io::Result<bool> {
    Ok(true)
}

#[cfg(unix)]
fn rename_no_replace(source: &Path, destination: &Path) -> io::Result<()> {
    renameat_with(CWD, source, CWD, destination, RenameFlags::NOREPLACE).map_err(Into::into)
}

#[cfg(not(unix))]
fn rename_no_replace(source: &Path, destination: &Path) -> io::Result<()> {
    if destination.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination exists",
        ));
    }
    fs::rename(source, destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_destination_created_during_preparation_does_not_overwrite_or_break_links() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap();
        let source = dir.join("old");
        let destination = dir.join("new");
        let index = dir.join("Index.md");
        fs::create_dir(&source).unwrap();
        fs::write(&index, "[Link](old/Note.md)").unwrap();
        let update = PreparedRewrite::new(
            &index,
            "[Link](old/Note.md)".into(),
            "[Link](new/Note.md)".into(),
            &dir,
        )
        .unwrap();

        let error = apply_rewrites(vec![update], || {
            fs::create_dir(&destination)?;
            rename_no_replace(&source, &destination)
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert!(source.is_dir());
        assert!(destination.is_dir());
        assert_eq!(fs::read_to_string(index).unwrap(), "[Link](old/Note.md)");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
    }

    #[test]
    fn rollback_preserves_a_concurrent_edit_and_keeps_the_backup() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap();
        let note = dir.join("Note.md");
        fs::write(&note, "Before").unwrap();
        let update = PreparedRewrite::new(&note, "Before".into(), "After".into(), &dir).unwrap();
        let backup = update.backup.path().to_owned();
        let error = apply_rewrites(vec![update], || {
            fs::write(&note, "External edit")?;
            Err(io::Error::other("Rename failed"))
        })
        .unwrap_err();
        assert!(error.to_string().contains(backup.to_str().unwrap()));
        assert_eq!(fs::read_to_string(backup).unwrap(), "Before");
        assert_eq!(fs::read_to_string(note).unwrap(), "External edit");
    }
}
