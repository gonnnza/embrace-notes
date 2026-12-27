use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use git2::{
    ErrorCode, FetchOptions, FileMode, Oid, PushOptions, Repository, Signature,
    build::TreeUpdateBuilder,
};
use tempfile::NamedTempFile;

use super::git::{
    IntegrationOutcome, PendingIntegration, load_pending, protect_outgoing_conflicts,
};
use crate::application::sync::{SavedChanges, SyncStatus};
mod incoming;

enum Job {
    Send(u64),
    Receive(u64),
}

const OUTBOX: &str = "refs/embrace/outbox";
const CONFIRMED: &str = "refs/embrace/confirmed";
const DESTINATION: &str = "refs/heads/main";

// A worker must never report an older push as confirmation of a newer save.
type Progress = Arc<Mutex<(u64, SyncStatus)>>;

pub(super) struct Outgoing {
    schedule: std::cell::Cell<(Instant, u64)>,
    queue: PathBuf,
    progress: Progress,
    wake: Option<mpsc::Sender<Job>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Outgoing {
    pub(super) fn open(root: &Path) -> Self {
        let mut outgoing = Self {
            schedule: std::cell::Cell::new((Instant::now(), 0)),
            queue: PathBuf::new(),
            progress: Arc::new(Mutex::new((0, SyncStatus::LocalOnly))),
            wake: None,
            worker: None,
        };
        if super::github::setup_state(root) == super::github::Setup::Configured
            && let Ok(repo) = super::github::open_for_sync(root)
            && repo.workdir() == Some(root)
        {
            outgoing.queue = repo.path().join("embrace-outgoing");
            if outgoing.start(repo).is_err() {
                outgoing.progress.lock().unwrap().1 = SyncStatus::QueueError;
            }
        }
        outgoing
    }

    pub(super) fn tick(&self) {
        let (next, delay) = self.schedule.get();
        let now = Instant::now();
        let status = self.status();
        if status == SyncStatus::Offline && delay == 0 && now < next {
            self.schedule.set((now + Duration::from_secs(15), 15));
            return;
        }
        if now < next {
            return;
        }
        match status {
            SyncStatus::Offline => {
                if self.queue.join("network-failure").is_file() {
                    self.retry();
                } else {
                    self.receive();
                }
                let delay = (delay * 2).clamp(15, 300);
                self.schedule.set((now + Duration::from_secs(delay), delay));
            }
            SyncStatus::Ready | SyncStatus::Synced | SyncStatus::Pending | SyncStatus::Rejected => {
                self.receive();
                self.schedule.set((now + Duration::from_secs(60), 0));
            }
            _ => (),
        }
    }

    fn start(&mut self, repo: Repository) -> io::Result<()> {
        fs::create_dir_all(&self.queue)?;
        let lock = File::create(self.queue.join("worker.lock"))?;
        lock.try_lock()?;
        let entries = queued(&self.queue)?;
        let tip = revision(&repo, OUTBOX).map_err(io::Error::other)?;
        let confirmed = revision(&repo, CONFIRMED).map_err(io::Error::other)?;
        let state = if revision(&repo, incoming::APPLYING)
            .map_err(io::Error::other)?
            .is_some()
        {
            SyncStatus::Recovery
        } else if let Some(plan) = load_pending(&repo).map_err(io::Error::other)? {
            integration_status(plan)
        } else if self.queue.join("network-failure").is_file() {
            SyncStatus::Offline
        } else if !entries.is_empty() || tip != confirmed {
            SyncStatus::Pending
        } else if tip.is_some() {
            SyncStatus::Synced
        } else {
            SyncStatus::Ready
        };
        *self.progress.lock().unwrap() = (entries.last().copied().unwrap_or(0), state);
        let (wake, jobs) = mpsc::channel();
        let progress = self.progress.clone();
        let queue = self.queue.clone();
        let worker = thread::Builder::new()
            .name("note-sync".into())
            .spawn(move || {
                let _lock = lock;
                while let Ok(mut job) = jobs.recv() {
                    while let Ok(next) = jobs.try_recv() {
                        job = next;
                    }
                    let sending = matches!(job, Job::Send(_));
                    let (generation, result) = match job {
                        Job::Send(id) => (id, send_pending(&repo, &queue, id)),
                        Job::Receive(id) => (id, incoming::receive(&repo, &queue, id)),
                    };
                    let marker = queue.join("network-failure");
                    if result == SyncStatus::Offline && sending {
                        let _ = File::create(marker);
                    } else {
                        let _ = fs::remove_file(marker);
                    }
                    let mut latest = progress.lock().unwrap();
                    if latest.0 == generation {
                        latest.1 = result;
                    }
                }
            })?;
        self.wake = Some(wake);
        self.worker = Some(worker);
        Ok(())
    }

    pub(super) fn receive(&self) -> bool {
        let Some(wake) = &self.wake else { return false };
        let mut progress = self.progress.lock().unwrap();
        if matches!(
            progress.1,
            SyncStatus::Conflicted(_)
                | SyncStatus::QueueError
                | SyncStatus::Recovery
                | SyncStatus::Sending
                | SyncStatus::Receiving
                | SyncStatus::Incoming
        ) {
            return false;
        }
        if wake.send(Job::Receive(progress.0)).is_err() {
            progress.1 = SyncStatus::QueueError;
            return false;
        }
        progress.1 = SyncStatus::Receiving;
        true
    }

    fn enqueue(&self, id: u64, path: &Path, contents: &[u8]) -> io::Result<()> {
        let mut snapshot = NamedTempFile::new_in(&self.queue)?;
        snapshot.write_all(path.as_os_str().as_encoded_bytes())?;
        snapshot.write_all(b"\0")?;
        snapshot.write_all(contents)?;
        snapshot.as_file().sync_all()?;
        snapshot.persist_noclobber(self.queue.join(id.to_string()))?;
        File::open(&self.queue)?.sync_all()
    }
}

impl Drop for Outgoing {
    fn drop(&mut self) {
        self.wake.take();
        // Release an idle worker's repository lock before another session reopens it.
        // An active network operation must not block closing the editor.
        if let Some(worker) = self.worker.take()
            && !matches!(
                self.status(),
                SyncStatus::Sending | SyncStatus::Receiving | SyncStatus::QueueError
            )
        {
            let _ = worker.join();
        }
    }
}

impl SavedChanges for Outgoing {
    fn saved(&self, relative: &Path, contents: &[u8]) {
        let Some(wake) = &self.wake else { return };
        self.schedule
            .set((Instant::now() + Duration::from_secs(60), 0));
        let mut progress = self.progress.lock().unwrap();
        progress.0 += 1;
        if self.enqueue(progress.0, relative, contents).is_err() {
            progress.1 = SyncStatus::QueueError;
            return;
        }
        if matches!(progress.1, SyncStatus::Conflicted(_) | SyncStatus::Recovery) {
            return;
        }
        progress.1 = if wake.send(Job::Send(progress.0)).is_ok() {
            SyncStatus::Sending
        } else {
            SyncStatus::QueueError
        };
    }

    fn retry(&self) -> bool {
        let Some(wake) = &self.wake else { return false };
        let mut progress = self.progress.lock().unwrap();
        if !matches!(
            progress.1,
            SyncStatus::Pending
                | SyncStatus::Rejected
                | SyncStatus::AccessDenied
                | SyncStatus::Offline
        ) {
            return false;
        }
        if wake.send(Job::Send(progress.0)).is_err() {
            progress.1 = SyncStatus::QueueError;
            return false;
        }
        progress.1 = SyncStatus::Sending;
        true
    }

    fn status(&self) -> SyncStatus {
        self.progress.lock().unwrap().1.clone()
    }
}

fn queued(queue: &Path) -> io::Result<Vec<u64>> {
    let mut ids = Vec::new();
    for entry in fs::read_dir(queue)? {
        if let Ok(id) = entry?.file_name().to_string_lossy().parse() {
            ids.push(id);
        }
    }
    ids.sort_unstable();
    Ok(ids)
}

fn revision(repo: &Repository, name: &str) -> Result<Option<Oid>, git2::Error> {
    match repo.refname_to_id(name) {
        Ok(oid) => Ok(Some(oid)),
        Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Build only from the last outgoing tree and the exact bytes saved by Embrace.
/// Never stage the working directory or publish unrelated local commits.
fn record(repo: &Repository, snapshot: &[u8]) -> Result<(), git2::Error> {
    let split = snapshot
        .iter()
        .position(|b| *b == 0)
        .ok_or_else(|| git2::Error::from_str("Invalid saved snapshot"))?;
    let name = std::str::from_utf8(&snapshot[..split])?;
    if !name.ends_with(".md")
        || name
            .split('/')
            .any(|part| matches!(part, "" | "." | ".." | ".git"))
    {
        return Err(git2::Error::from_str("Invalid saved note path"));
    }
    let base = match revision(repo, OUTBOX)? {
        Some(tip) => Some(tip),
        None => revision(repo, "refs/remotes/embrace/main")?,
    };
    let parent = base.map(|oid| repo.find_commit(oid)).transpose()?;
    let tree = match &parent {
        Some(commit) => commit.tree()?,
        None => repo.find_tree(repo.treebuilder(None)?.write()?)?,
    };
    let blob = repo.blob(&snapshot[split + 1..])?;
    let updated = TreeUpdateBuilder::new()
        .upsert(name, blob, FileMode::Blob)
        .create_updated(repo, &tree)?;
    if updated == tree.id() {
        if let Some(tip) = base {
            repo.reference(OUTBOX, tip, true, "Record unchanged note")?;
        }
        return Ok(());
    }
    let signature = repo
        .signature()
        .or_else(|_| Signature::now("Embrace Notes", "notes@embrace.invalid"))?;
    repo.commit(
        Some(OUTBOX),
        &signature,
        &signature,
        "Save note",
        &repo.find_tree(updated)?,
        &parent.iter().collect::<Vec<_>>(),
    )?;
    Ok(())
}

fn integration_status(plan: PendingIntegration) -> SyncStatus {
    match plan.outcome {
        IntegrationOutcome::Conflicted { paths } => SyncStatus::Conflicted(
            paths
                .into_iter()
                .map(|path| {
                    String::from_utf8_lossy(&path)
                        .chars()
                        .map(|c| if c.is_control() { '�' } else { c })
                        .collect()
                })
                .collect(),
        ),
        _ => SyncStatus::Rejected,
    }
}

/// Fetch only the remote tip into a private tracking ref. No checkout, index
/// update, forced push or changes to the user's FETCH_HEAD are necessary.
fn fetch_tip(repo: &Repository) -> Result<Option<Oid>, git2::Error> {
    const INCOMING: &str = "refs/embrace/incoming";
    let configured = repo.find_remote("embrace")?;
    let url = configured.pushurl()?.unwrap_or(configured.url()?);
    if !super::github::supported_remote(url) {
        return Err(git2::Error::from_str("Unsupported remote"));
    }
    let mut remote = repo.remote_anonymous(url)?;
    let mut options = FetchOptions::new();
    options
        .remote_callbacks(super::github::sync_callbacks(repo, url))
        .download_tags(git2::AutotagOption::None)
        .update_fetchhead(false);
    remote.fetch(
        &[&format!("+{DESTINATION}:{INCOMING}")],
        Some(&mut options),
        None,
    )?;
    if !remote.list()?.iter().any(|head| head.name() == DESTINATION) {
        return Ok(None);
    }
    repo.refname_to_id(INCOMING).map(Some)
}

fn inspect_rejection(repo: &Repository) -> Result<SyncStatus, git2::Error> {
    let outgoing = repo.refname_to_id(OUTBOX)?;
    let Some(incoming) = fetch_tip(repo)? else {
        return Ok(SyncStatus::Rejected);
    };
    Ok(protect_outgoing_conflicts(repo, outgoing, incoming)?
        .map(integration_status)
        .unwrap_or(SyncStatus::Rejected))
}

fn send_pending(repo: &Repository, queue: &Path, generation: u64) -> SyncStatus {
    match load_pending(repo) {
        Ok(Some(plan)) => return integration_status(plan),
        Err(_) => return SyncStatus::QueueError,
        Ok(None) => (),
    }
    if flush_queue(repo, queue, generation).is_err() {
        return SyncStatus::Pending;
    }
    if let (Ok(tip), Ok(confirmed)) = (revision(repo, OUTBOX), revision(repo, CONFIRMED))
        && tip == confirmed
    {
        return incoming::receive(repo, queue, generation);
    }
    match push(repo) {
        Ok(()) => SyncStatus::Synced,
        Err(error) => match error.code() {
            ErrorCode::NotFastForward | ErrorCode::Conflict => {
                inspect_rejection(repo).unwrap_or(SyncStatus::Rejected)
            }
            _ => classify(&error),
        },
    }
}

fn flush_queue(repo: &Repository, queue: &Path, generation: u64) -> io::Result<()> {
    for id in queued(queue)?
        .into_iter()
        .take_while(|id| *id <= generation)
    {
        let path = queue.join(id.to_string());
        record(repo, &fs::read(&path)?).map_err(io::Error::other)?;
        fs::remove_file(path)?;
    }
    Ok(())
}

fn classify(error: &git2::Error) -> SyncStatus {
    let message = error.message().to_ascii_lowercase();
    if matches!(error.code(), ErrorCode::Auth | ErrorCode::Certificate)
        || [
            "authentication failed",
            "failed to authenticate ssh session",
            "permission denied (publickey)",
            "repository not found",
            "failed to connect to the ssh agent",
            "no ssh agent",
        ]
        .iter()
        .any(|cause| message.contains(cause))
    {
        SyncStatus::AccessDenied
    } else if matches!(
        error.class(),
        git2::ErrorClass::Net | git2::ErrorClass::Ssh | git2::ErrorClass::Os
    ) && (error.code() == ErrorCode::Timeout
        || [
            "network is unreachable",
            "no route to host",
            "temporary failure in name resolution",
            "connection timed out",
            "network is down",
        ]
        .iter()
        .any(|cause| message.contains(cause)))
    {
        SyncStatus::Offline
    } else {
        SyncStatus::Pending
    }
}

fn push(repo: &Repository) -> Result<(), git2::Error> {
    let tip = repo.refname_to_id(OUTBOX)?;
    let mut remote = repo.find_remote("embrace")?;
    let url = remote.pushurl()?.unwrap_or(remote.url()?);
    if !super::github::supported_remote(url) {
        return Err(git2::Error::from_str(
            "Expected a GitHub SSH or local remote",
        ));
    }
    let mut rejected = false;
    {
        let mut callbacks = super::github::sync_callbacks(repo, url);
        callbacks.push_update_reference(|name, status| {
            rejected |= name != DESTINATION || status.is_some();
            Ok(())
        });
        let mut options = PushOptions::new();
        options.remote_callbacks(callbacks);
        remote.push(&[&format!("{OUTBOX}:{DESTINATION}")], Some(&mut options))?;
    }
    if rejected {
        return Err(git2::Error::new(
            ErrorCode::Conflict,
            git2::ErrorClass::Reference,
            "Remote rejected the update",
        ));
    }
    repo.reference(CONFIRMED, tip, true, "Confirm note push")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::{Error, ErrorClass};

    #[test]
    fn diagnostics_require_evidence_and_never_expose_transport_details() {
        for (code, class, message, expected) in [
            (
                ErrorCode::GenericError,
                ErrorClass::Net,
                "Network is unreachable",
                SyncStatus::Offline,
            ),
            (
                ErrorCode::Timeout,
                ErrorClass::Net,
                "Timed out",
                SyncStatus::Offline,
            ),
            (
                ErrorCode::Auth,
                ErrorClass::Ssh,
                "Private diagnostic",
                SyncStatus::AccessDenied,
            ),
            (
                ErrorCode::Certificate,
                ErrorClass::Ssh,
                "Host key mismatch",
                SyncStatus::AccessDenied,
            ),
            (
                ErrorCode::GenericError,
                ErrorClass::Ssh,
                "Repository not found",
                SyncStatus::AccessDenied,
            ),
            (
                ErrorCode::GenericError,
                ErrorClass::Net,
                "Unexpected response",
                SyncStatus::Pending,
            ),
        ] {
            assert_eq!(classify(&Error::new(code, class, message)), expected);
        }
    }
}
