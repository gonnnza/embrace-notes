use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use git2::{ErrorCode, Oid, Repository, Signature};
use tempfile::NamedTempFile;

use super::{
    CONFIRMED, Job, OUTBOX, Outgoing, classify, fetch_tip, flush_queue, integration_status, queued,
    revision,
};
use crate::application::sync::{Conflict, SyncStatus};
use crate::infrastructure::filesystem::{check_directory, valid_note_path};
use crate::infrastructure::git::{
    IntegrationOutcome, PENDING_REF, load_pending, protect_outgoing_conflicts,
};

pub(super) const APPLYING: &str = "refs/embrace/integration/applying";
const INCOMING: &str = "refs/embrace/incoming";
type Resolutions = [(PathBuf, Option<String>)];

fn base(repo: &Repository) -> Result<Option<Oid>, git2::Error> {
    match revision(repo, OUTBOX)? {
        Some(id) => Ok(Some(id)),
        None => revision(repo, "refs/remotes/embrace/main"),
    }
}

pub(super) fn receive(repo: &Repository, queue: &Path, generation: u64) -> SyncStatus {
    if flush_queue(repo, queue, generation).is_err() {
        return SyncStatus::QueueError;
    }
    let result = (|| {
        let local = base(repo)?;
        let Some(remote) = fetch_tip(repo)? else {
            return Ok(if local.is_some() {
                SyncStatus::Pending
            } else {
                SyncStatus::Ready
            });
        };
        if let Some(id) = local {
            if id == remote {
                if revision(repo, OUTBOX)?.is_some() {
                    repo.reference(CONFIRMED, id, true, "Confirm previously delivered notes")?;
                }
                return Ok(SyncStatus::Synced);
            }
            if repo.graph_descendant_of(id, remote)? {
                return Ok(SyncStatus::Pending);
            }
        }
        Ok(SyncStatus::Incoming)
    })();
    result.unwrap_or_else(|e| classify(&e))
}

fn note_at(repo: &Repository, id: Oid, path: &Path) -> io::Result<Option<String>> {
    let tree = repo
        .find_commit(id)
        .and_then(|c| c.tree())
        .map_err(io::Error::other)?;
    let entry = match tree.get_path(path) {
        Ok(entry) => entry,
        Err(e) if e.code() == ErrorCode::NotFound => return Ok(None),
        Err(e) => return Err(io::Error::other(e)),
    };
    if !matches!(entry.filemode(), 0o100644 | 0o100755) {
        return Err(io::Error::other("Tipo de archivo no compatible"));
    }
    let blob = repo.find_blob(entry.id()).map_err(io::Error::other)?;
    String::from_utf8(blob.content().to_vec())
        .map(Some)
        .map_err(io::Error::other)
}

fn conflict_paths(repo: &Repository) -> io::Result<(Oid, Vec<PathBuf>)> {
    let plan = load_pending(repo)
        .map_err(io::Error::other)?
        .ok_or_else(|| io::Error::other("No hay un conflicto pendiente"))?;
    let IntegrationOutcome::Conflicted { mut paths } = plan.outcome else {
        return Err(io::Error::other(
            "La integración pendiente no es un conflicto",
        ));
    };
    // Later local saves may add conflicts while the original journal remains
    // pinned. Include those paths in the comparison without losing either tip.
    let latest = repo.refname_to_id(OUTBOX).map_err(io::Error::other)?;
    if latest != plan.local {
        let index = repo
            .merge_commits(
                &repo.find_commit(latest).map_err(io::Error::other)?,
                &repo.find_commit(plan.remote).map_err(io::Error::other)?,
                None,
            )
            .map_err(io::Error::other)?;
        for conflict in index.conflicts().map_err(io::Error::other)? {
            let conflict = conflict.map_err(io::Error::other)?;
            paths.extend(
                [conflict.ancestor, conflict.our, conflict.their]
                    .into_iter()
                    .flatten()
                    .map(|entry| entry.path),
            );
        }
        paths.sort();
        paths.dedup();
    }
    let mut names = Vec::new();
    for path in paths {
        let name = PathBuf::from(String::from_utf8(path).map_err(io::Error::other)?);
        if !valid_note_path(&name) {
            return Err(io::Error::other(
                "El conflicto incluye archivos que no son notas",
            ));
        }
        names.push(name);
    }
    Ok((plan.remote, names))
}

impl Outgoing {
    pub(crate) fn incoming_affects(&self, root: &Path, path: &Path) -> io::Result<bool> {
        let repo = Repository::open(root).map_err(io::Error::other)?;
        let remote = repo.refname_to_id(INCOMING).map_err(io::Error::other)?;
        let before = base(&repo)
            .map_err(io::Error::other)?
            .map(|id| note_at(&repo, id, path))
            .transpose()?
            .flatten();
        Ok(before != note_at(&repo, remote, path)?)
    }

    pub(crate) fn conflicts(&self, root: &Path) -> io::Result<Vec<Conflict>> {
        let progress = self.progress.lock().unwrap();
        if !matches!(progress.1, SyncStatus::Conflicted(_)) {
            return Err(io::Error::other("No hay conflictos activos"));
        }
        let repo = Repository::open(root).map_err(io::Error::other)?;
        flush_queue(&repo, &self.queue, progress.0)?;
        let (remote, paths) = conflict_paths(&repo)?;
        let local = repo.refname_to_id(OUTBOX).map_err(io::Error::other)?;
        paths
            .into_iter()
            .map(|path| {
                Ok(Conflict {
                    local: note_at(&repo, local, &path)?,
                    remote: note_at(&repo, remote, &path)?,
                    path,
                })
            })
            .collect()
    }

    /// Only the UI thread applies prepared changes, never the network worker.
    pub(crate) fn apply(&self, root: &Path, resolutions: Option<&Resolutions>) -> io::Result<()> {
        let mut progress = self.progress.lock().unwrap();
        match (&progress.1, resolutions) {
            (SyncStatus::Incoming | SyncStatus::Recovery, None)
            | (SyncStatus::Conflicted(_), Some(_)) => (),
            _ => {
                return Err(io::Error::other(
                    "No hay una integración lista para aplicar",
                ));
            }
        }
        let repo = Repository::open(root).map_err(io::Error::other)?;
        let recovery = progress.1 == SyncStatus::Recovery;
        let result = (|| {
            if !recovery {
                if resolutions.is_some() {
                    flush_queue(&repo, &self.queue, progress.0)?;
                }
                let (remote, paths) = if let Some(choices) = resolutions {
                    let (remote, paths) = conflict_paths(&repo)?;
                    if !choices.iter().map(|(p, _)| p).eq(paths.iter()) {
                        return Err(io::Error::other("Faltan notas por resolver"));
                    }
                    (remote, paths)
                } else {
                    (
                        repo.refname_to_id(INCOMING).map_err(io::Error::other)?,
                        Vec::new(),
                    )
                };
                let local = base(&repo).map_err(io::Error::other)?;
                if !paths.is_empty() {
                    let id = local.ok_or_else(|| io::Error::other("Falta la versión local"))?;
                    for path in &paths {
                        if read_disk(root, path)? != note_at(&repo, id, path)? {
                            return Err(io::Error::other(format!(
                                "Cambió {} en disco. Se conservan ambas versiones.",
                                path.display()
                            )));
                        }
                    }
                }
                if let Some(id) = local
                    && paths.is_empty()
                    && let Some(plan) =
                        protect_outgoing_conflicts(&repo, id, remote).map_err(io::Error::other)?
                {
                    return Ok(integration_status(plan));
                }
                let next =
                    candidate(&repo, local, remote, resolutions).map_err(io::Error::other)?;
                let changes = changes(&repo, local, next)?;
                validate(root, &changes, false)?;
                let next_commit = repo.find_commit(next).map_err(io::Error::other)?;
                let previous = local
                    .map(|id| repo.find_commit(id))
                    .transpose()
                    .map_err(io::Error::other)?;
                let mut parents = vec![&next_commit];
                parents.extend(previous.iter());
                let signature = signature().map_err(io::Error::other)?;
                let journal = repo
                    .commit(
                        None,
                        &signature,
                        &signature,
                        if next == remote { "receive" } else { "merge" },
                        &next_commit.tree().map_err(io::Error::other)?,
                        &parents,
                    )
                    .map_err(io::Error::other)?;
                repo.reference(APPLYING, journal, false, "Begin applying saved notes")
                    .map_err(io::Error::other)?;
            }
            finish(&repo, root, recovery)
        })();
        match result {
            Ok(state) => {
                progress.1 = state;
                if (progress.1 == SyncStatus::Pending || !queued(&self.queue)?.is_empty())
                    && !matches!(progress.1, SyncStatus::Conflicted(_))
                    && let Some(wake) = &self.wake
                {
                    progress.1 = if wake.send(Job::Send(progress.0)).is_ok() {
                        SyncStatus::Sending
                    } else {
                        SyncStatus::QueueError
                    };
                }
                Ok(())
            }
            Err(e) => {
                if repo.find_reference(APPLYING).is_ok() {
                    progress.1 = SyncStatus::Recovery;
                } else if resolutions.is_none() {
                    progress.1 = SyncStatus::Review;
                }
                Err(e)
            }
        }
    }
}

fn signature() -> Result<Signature<'static>, git2::Error> {
    Signature::now("Embrace Notes", "notes@embrace.invalid")
}

fn candidate(
    repo: &Repository,
    base: Option<Oid>,
    remote: Oid,
    choices: Option<&Resolutions>,
) -> Result<Oid, git2::Error> {
    let Some(local) = base else { return Ok(remote) };
    if choices.is_none() && repo.graph_descendant_of(remote, local)? {
        return Ok(remote);
    }
    let ours = repo.find_commit(local)?;
    let theirs = repo.find_commit(remote)?;
    let mut index = repo.merge_commits(&ours, &theirs, None)?;
    for (path, text) in choices.unwrap_or_default() {
        let mut entry = index
            .get_path(path, 2)
            .or_else(|| index.get_path(path, 3))
            .or_else(|| index.get_path(path, 0));
        if index.get_path(path, 1).is_some()
            || index.get_path(path, 2).is_some()
            || index.get_path(path, 3).is_some()
        {
            index.conflict_remove(path)?;
        }
        if let Some(text) = text {
            let entry = entry
                .as_mut()
                .ok_or_else(|| git2::Error::from_str("Missing conflict entry"))?;
            entry.id = repo.blob(text.as_bytes())?;
            entry.flags = 0;
            entry.mode = 0o100644;
            index.add(entry)?;
        } else if index.get_path(path, 0).is_some() {
            index.remove(path, 0)?;
        }
    }
    if index.has_conflicts() {
        return Err(git2::Error::from_str("Hay conflictos sin resolver"));
    }
    let tree = repo.find_tree(index.write_tree_to(repo)?)?;
    let signature = signature()?;
    repo.commit(
        None,
        &signature,
        &signature,
        "Integrate notes",
        &tree,
        &[&ours, &theirs],
    )
}

struct Change {
    path: PathBuf,
    before: Option<String>,
    after: Option<String>,
}

fn changes(repo: &Repository, local: Option<Oid>, next: Oid) -> io::Result<Vec<Change>> {
    let before = local
        .map(|id| repo.find_commit(id)?.tree())
        .transpose()
        .map_err(io::Error::other)?;
    let after = repo
        .find_commit(next)
        .and_then(|c| c.tree())
        .map_err(io::Error::other)?;
    let diff = repo
        .diff_tree_to_tree(before.as_ref(), Some(&after), None)
        .map_err(io::Error::other)?;
    let mut changes = Vec::new();
    for delta in diff.deltas() {
        let path = delta
            .new_file()
            .path()
            .ok_or_else(|| io::Error::other("Ruta remota inválida"))?
            .to_owned();
        if path.extension().is_none_or(|ext| ext != "md") {
            continue;
        }
        if !valid_note_path(&path) {
            return Err(io::Error::other("Ruta de nota reservada o inválida"));
        }
        changes.push(Change {
            before: local
                .map(|id| note_at(repo, id, &path))
                .transpose()?
                .flatten(),
            after: note_at(repo, next, &path)?,
            path,
        });
    }
    Ok(changes)
}

fn read_disk(root: &Path, relative: &Path) -> io::Result<Option<String>> {
    let mut parent = root.to_owned();
    check_directory(root)?;
    for part in relative.parent().unwrap().components() {
        parent.push(part);
        match parent.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Ok(meta) if meta.is_dir() => (),
            _ => return Err(io::Error::other("Carpeta local no segura")),
        }
    }
    let path = root.join(relative);
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(meta) if meta.is_file() && !meta.permissions().readonly() => {
            fs::read_to_string(path).map(Some)
        }
        _ => Err(io::Error::other(format!(
            "No se puede actualizar {}",
            relative.display()
        ))),
    }
}

fn validate(root: &Path, changes: &[Change], recovery: bool) -> io::Result<()> {
    for change in changes {
        let current = read_disk(root, &change.path)?;
        if current != change.before && !(recovery && current == change.after) {
            return Err(io::Error::other(format!(
                "Cambio local en {}. Revisá la nota antes de continuar.",
                change.path.display()
            )));
        }
    }
    Ok(())
}

fn finish(repo: &Repository, root: &Path, recovery: bool) -> io::Result<SyncStatus> {
    let mut journal = repo.find_reference(APPLYING).map_err(io::Error::other)?;
    let record = journal.peel_to_commit().map_err(io::Error::other)?;
    let next = record.parent_id(0).map_err(io::Error::other)?;
    let local = if record.parent_count() == 2 {
        Some(record.parent_id(1).map_err(io::Error::other)?)
    } else {
        None
    };
    let current = base(repo).map_err(io::Error::other)?;
    if current != local && current != Some(next) {
        return Err(io::Error::other("La revisión local cambió"));
    }
    let changes = changes(repo, local, next)?;
    validate(root, &changes, recovery)?;
    for change in changes {
        let current = read_disk(root, &change.path)?;
        if current == change.after {
            continue;
        }
        if current != change.before {
            return Err(io::Error::other("La copia local cambió"));
        }
        let path = root.join(&change.path);
        if let Some(text) = &change.after {
            let parent = path.parent().unwrap();
            fs::create_dir_all(parent)?;
            check_directory(parent)?;
            let mut file = NamedTempFile::new_in(parent)?;
            file.write_all(text.as_bytes())?;
            file.as_file().sync_all()?;
            if current.is_none() {
                file.persist_noclobber(path)?;
            } else {
                if read_disk(root, &change.path)? != current {
                    return Err(io::Error::other("La nota cambió"));
                }
                file.persist(path)?;
            }
        } else {
            fs::remove_file(path)?;
        }
    }
    repo.reference(OUTBOX, next, true, "Apply incoming notes")
        .map_err(io::Error::other)?;
    let state = if record.message_bytes() == b"receive" {
        repo.reference(CONFIRMED, next, true, "Confirm received notes")
            .map_err(io::Error::other)?;
        SyncStatus::Synced
    } else {
        SyncStatus::Pending
    };
    if let Ok(mut pending) = repo.find_reference(PENDING_REF) {
        pending.delete().map_err(io::Error::other)?;
    }
    journal.delete().map_err(io::Error::other)?;
    Ok(state)
}
