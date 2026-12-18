use git2::{Error, ErrorCode, FileMode, Oid, Repository, Signature};

pub(super) const PENDING_REF: &str = "refs/embrace/integration/pending";
const RECORD_VERSION: &str = "Embrace integration record v1";

#[derive(Debug, PartialEq, Eq)]
pub struct PendingIntegration {
    pub local: Oid,
    pub remote: Oid,
    pub outcome: IntegrationOutcome,
}

#[derive(Debug, PartialEq, Eq)]
pub enum IntegrationOutcome {
    FastForward { tree: Oid },
    Merged { tree: Oid },
    Conflicted { paths: Vec<Vec<u8>> },
}

/// Prepare an already-fetched commit without changing HEAD, the index or the working tree.
/// Return `None` when HEAD already includes the incoming commit.
pub fn prepare_integration(
    repo: &Repository,
    incoming: Oid,
) -> Result<Option<PendingIntegration>, Error> {
    prepare_between(repo, repo.head()?.peel_to_commit()?.id(), incoming, false)
}

/// The notes outbox can diverge even when the user's HEAD is unrelated or unborn.
/// Only persist actual conflicts here; a compatible merge belongs to reception.
pub(super) fn protect_outgoing_conflicts(
    repo: &Repository,
    outgoing: Oid,
    incoming: Oid,
) -> Result<Option<PendingIntegration>, Error> {
    prepare_between(repo, outgoing, incoming, true)
}

fn prepare_between(
    repo: &Repository,
    local_id: Oid,
    incoming: Oid,
    conflicts_only: bool,
) -> Result<Option<PendingIntegration>, Error> {
    if load_pending(repo)?.is_some() {
        return Err(Error::new(
            ErrorCode::Exists,
            git2::ErrorClass::Reference,
            "Resolve or inspect the existing pending integration first",
        ));
    }

    let local = repo.find_commit(local_id)?;
    let remote = repo.find_commit(incoming)?;
    if local.id() == remote.id() || repo.graph_descendant_of(local.id(), remote.id())? {
        return Ok(None);
    }

    let outcome = if repo.graph_descendant_of(remote.id(), local.id())? {
        if conflicts_only {
            return Ok(None);
        }
        IntegrationOutcome::FastForward {
            tree: remote.tree_id(),
        }
    } else {
        let mut merged = repo.merge_commits(&local, &remote, None)?;
        if merged.has_conflicts() {
            let mut paths = Vec::new();
            for conflict in merged.conflicts()? {
                let conflict = conflict?;
                paths.extend(
                    [conflict.ancestor, conflict.our, conflict.their]
                        .into_iter()
                        .flatten()
                        .map(|entry| entry.path),
                );
            }
            paths.sort_unstable();
            paths.dedup();
            IntegrationOutcome::Conflicted { paths }
        } else if conflicts_only {
            return Ok(None);
        } else {
            IntegrationOutcome::Merged {
                tree: merged.write_tree_to(repo)?,
            }
        }
    };

    let mut record = repo.treebuilder(None)?;
    match &outcome {
        IntegrationOutcome::FastForward { tree } => {
            record.insert("fast-forward", *tree, FileMode::Tree.into())?;
        }
        IntegrationOutcome::Merged { tree } => {
            record.insert("merged", *tree, FileMode::Tree.into())?;
        }
        IntegrationOutcome::Conflicted { paths } => {
            // Git paths cannot contain NUL. Keep the original bytes even for non-UTF-8 names.
            let blob = repo.blob(&paths.join(&0))?;
            record.insert("conflicts", blob, FileMode::Blob.into())?;
        }
    }

    // Publish one reference only after the complete record is available. Both parents
    // and the candidate tree remain reachable even if the tracking branch later moves.
    let tree = repo.find_tree(record.write()?)?;
    let signature = Signature::now("Embrace Notes", "integration@embrace.invalid")?;
    let journal = repo.commit(
        None,
        &signature,
        &signature,
        RECORD_VERSION,
        &tree,
        &[&local, &remote],
    )?;
    repo.reference(PENDING_REF, journal, false, "Record pending integration")?;

    Ok(Some(PendingIntegration {
        local: local.id(),
        remote: remote.id(),
        outcome,
    }))
}

/// Read the last prepared integration after reopening the repository.
pub fn load_pending(repo: &Repository) -> Result<Option<PendingIntegration>, Error> {
    let reference = match repo.find_reference(PENDING_REF) {
        Ok(reference) => reference,
        Err(error) if error.code() == ErrorCode::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let journal = reference.peel_to_commit()?;
    let record = journal.tree()?;
    if journal.parent_count() != 2 || journal.message()? != RECORD_VERSION || record.len() != 1 {
        return Err(Error::from_str("Invalid pending integration record"));
    }

    let entry = record
        .get(0)
        .ok_or_else(|| Error::from_str("Missing pending integration outcome"))?;
    let outcome = match entry.name()? {
        "fast-forward" => IntegrationOutcome::FastForward {
            tree: repo.find_tree(entry.id())?.id(),
        },
        "merged" => IntegrationOutcome::Merged {
            tree: repo.find_tree(entry.id())?.id(),
        },
        "conflicts" => {
            let blob = repo.find_blob(entry.id())?;
            let paths = blob
                .content()
                .split(|byte| *byte == 0)
                .map(<[u8]>::to_vec)
                .collect::<Vec<_>>();
            if paths.iter().any(Vec::is_empty) {
                return Err(Error::from_str(
                    "Invalid pending integration conflict paths",
                ));
            }
            IntegrationOutcome::Conflicted { paths }
        }
        _ => return Err(Error::from_str("Unknown pending integration outcome")),
    };
    Ok(Some(PendingIntegration {
        local: journal.parent_id(0)?,
        remote: journal.parent_id(1)?,
        outcome,
    }))
}
