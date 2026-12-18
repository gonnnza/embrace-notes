use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use git2::{ObjectType, Oid, Repository};
use tempfile::NamedTempFile;

use super::{Notebook, check_directory, read_note, valid_note_path};

pub struct Version {
    pub label: String,
    pub text: String,
}

fn directory(root: &Path, relative: &Path) -> io::Result<PathBuf> {
    let key = Oid::hash_object(ObjectType::Blob, relative.as_os_str().as_encoded_bytes())
        .map_err(io::Error::other)?;
    Ok(root.join(".embrace-history").join(key.to_string()))
}

/// Retain the previous disk bytes even in notebooks without a Git repository.
pub(super) fn archive(root: &Path, relative: &Path, original: &str) -> io::Result<()> {
    let directory = directory(root, relative)?;
    for path in [directory.parent().unwrap(), &directory] {
        match fs::create_dir(path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => check_directory(path)?,
            result => result?,
        }
    }
    let mut copy = NamedTempFile::new_in(&directory)?;
    copy.write_all(original.as_bytes())?;
    copy.as_file().sync_all()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    copy.persist_noclobber(directory.join(format!("{:032}.txt", now.as_nanos())))?;
    Ok(())
}

impl Notebook {
    pub fn history(&self, relative: &Path) -> io::Result<Vec<Version>> {
        if !valid_note_path(relative) {
            return Err(io::Error::other("Ruta de nota no válida"));
        }
        let mut versions = Vec::new();
        let file = self.root.join(relative);
        check_directory(file.parent().unwrap())?;
        let current = read_note(&file)?;
        let mut seen = std::collections::HashSet::new();
        let mut add = |text: String, label: String| {
            if text != current
                && let Ok(id) = Oid::hash_object(ObjectType::Blob, text.as_bytes())
                && seen.insert(id)
            {
                versions.push(Version { label, text });
            }
        };
        let dir = directory(&self.root, relative)?;
        if dir.try_exists()? {
            check_directory(&dir)?;
            let mut paths = fs::read_dir(dir)?
                .map(|e| e.map(|e| e.path()))
                .collect::<io::Result<Vec<_>>>()?;
            paths.sort_unstable();
            for path in paths.into_iter().rev() {
                if path.extension().is_some_and(|ext| ext == "txt") {
                    add(read_note(&path)?, "Local".into());
                }
            }
        }
        if let Ok(repo) = Repository::open(&self.root) {
            let mut walk = repo.revwalk().map_err(io::Error::other)?;
            for name in ["refs/embrace/outbox", "HEAD"] {
                if let Ok(id) = repo.refname_to_id(name) {
                    walk.push(id).map_err(io::Error::other)?;
                }
            }
            for id in walk {
                let id = id.map_err(io::Error::other)?;
                let tree = repo
                    .find_commit(id)
                    .and_then(|c| c.tree())
                    .map_err(io::Error::other)?;
                if let Ok(entry) = tree.get_path(relative)
                    && matches!(entry.filemode(), 0o100644 | 0o100755)
                    && let Ok(blob) = repo.find_blob(entry.id())
                    && let Ok(text) = std::str::from_utf8(blob.content())
                {
                    add(text.to_owned(), format!("Git {}", &id.to_string()[..8]));
                }
            }
        }
        Ok(versions)
    }
}
