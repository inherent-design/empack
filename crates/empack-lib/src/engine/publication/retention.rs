//! Own recovery copies from pre-intent preparation through settled retirement.
use super::*;

#[derive(Default)]
struct RetiredImages {
    files: u64,
    bytes: u64,
}

/// The publication owner still holds its exclusive lock. Validate the whole
/// selected set before unlinking any copy. Unsettled copies and unknown names remain.
pub(super) fn settle_payloads(
    state: &Dir,
    journal: &Journal,
    hook: &mut dyn FnMut(PublicationPoint) -> Result<()>,
) -> PayloadRetirement {
    settle_selected_payloads(state, journal, hook, None).0
}

pub(super) fn settle_selected_payloads(
    state: &Dir,
    journal: &Journal,
    hook: &mut dyn FnMut(PublicationPoint) -> Result<()>,
    expected: Option<&ImageReadSet>,
) -> (PayloadRetirement, u64, u64) {
    if !journal.committed {
        return (
            PayloadRetirement::Pending {
                diagnostic: format!(
                    "Operation {} is not committed; recovery images remain required for recovery",
                    journal.operation
                ),
                removed_files: 0,
                removed_bytes: 0,
            },
            0,
            0,
        );
    }
    let mut retired = RetiredImages::default();
    let observation = match reclaim_settled_payloads(state, journal, hook, &mut retired, expected) {
        Ok(()) => PayloadRetirement::Retired,
        Err(error) => PayloadRetirement::Pending {
            diagnostic: format!(
                "Publication {} is committed; recovery-image retirement is pending after {} observed removals ({} logical bytes): {error:#}. Do not repeat publication to retry cleanup.",
                journal.operation, retired.files, retired.bytes
            ),
            removed_files: retired.files,
            removed_bytes: retired.bytes,
        },
    };
    (observation, retired.files, retired.bytes)
}

/// Opaque native observations; serializing a preview cannot recreate these handles/identities.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ImageReadSet {
    Absent,
    Present {
        directory: ObjectIdentity,
        modified: cap_std::time::SystemTime,
        files: Vec<(String, ObjectIdentity, SystemTime, u64)>,
    },
}
impl ImageReadSet {
    pub(super) fn files(&self) -> impl Iterator<Item = (&str, u64)> {
        let values: &[(String, ObjectIdentity, SystemTime, u64)] = match self {
            Self::Absent => &[],
            Self::Present { files, .. } => files,
        };
        values
            .iter()
            .map(|(name, _, _, bytes)| (name.as_str(), *bytes))
    }
}

pub(super) fn observe_images(
    state: &Dir,
    journal: &Journal,
    cancel: &Cancellation,
) -> Result<(Option<Dir>, ImageReadSet)> {
    ensure!(journal.committed, "Active recovery copies remain required");
    PortableRelPath::parse(&journal.operation, PathSyntax::ArtifactName)?;
    ensure!(
        journal.operation.starts_with("op-"),
        "Invalid retention operation"
    );
    let retained = match state.open_dir_nofollow(&journal.operation) {
        Ok(directory) => directory,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((None, ImageReadSet::Absent));
        }
        Err(error) => return Err(error.into()),
    };
    native::reject_reparse(&retained.try_clone()?.into_std_file())?;
    for entry in retained.entries()? {
        let name = entry?.file_name();
        ensure!(
            name.to_str()
                .is_some_and(|n| journal.retained_files.contains(n)),
            "Unknown retained object blocks retirement; preserve the operation for inspection"
        );
    }
    let directory_modified = retained.dir_metadata()?.modified()?;
    let mut selected = Vec::new();
    for name in &journal.retained_files {
        let (kind, index) = name
            .split_once('-')
            .context("Unknown retained object declaration")?;
        ensure!(
            matches!(kind, "before" | "after" | "restore"),
            "Unknown retained object declaration"
        );
        let index: usize = index.parse().context("Invalid recovery-image index")?;
        ensure!(
            format!("{kind}-{index}") == *name,
            "Noncanonical recovery-image name"
        );
        PortableRelPath::parse(name, PathSyntax::ArtifactName)?;
        let mut file = match native::open_file(&retained, name) {
            Ok(file) => file,
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
            {
                continue;
            }
            Err(error) => return Err(error),
        };
        let expected = if let Some(images) = &journal.retained_images {
            images.get(name)
        } else if !journal.restoring {
            // Schema 5 still has its original indices until it changes direction.
            journal.changes.get(index).and_then(|change| match kind {
                "before" => change.before.as_ref(),
                "after" => change.after.as_ref(),
                _ => None,
            })
        } else if kind == "restore" {
            journal
                .changes
                .get(index)
                .and_then(|change| change.after.as_ref())
        } else {
            // A legacy restoring journal lost the original index mapping.
            // Preserve those images instead of guessing from the reduced plan.
            None
        }
        .context("Recovery image lacks verified provenance; preserve it for inspection")?;
        let identity = native::identity(&file)?;
        let metadata = file.metadata()?;
        require_single_link(&file)?;
        let (digest, bytes) =
            copy_bounded(&mut file, &mut std::io::sink(), expected.bytes, cancel)?;
        ensure!(
            digest == expected.sha256 && bytes == expected.bytes,
            "Recovery image changed; preserve it for inspection"
        );
        ensure!(
            native::identity(&file)? == identity
                && file.metadata()?.modified()? == metadata.modified()?,
            "Recovery image changed during verification"
        );
        selected.push((name.clone(), identity, metadata.modified()?, metadata.len()));
    }
    ensure!(
        retained.dir_metadata()?.modified()? == directory_modified,
        "Retained directory changed during inspection"
    );
    let read_set = ImageReadSet::Present {
        directory: native::directory_identity(&retained)?,
        modified: directory_modified,
        files: selected,
    };
    Ok((Some(retained), read_set))
}

fn reclaim_settled_payloads(
    state: &Dir,
    journal: &Journal,
    hook: &mut dyn FnMut(PublicationPoint) -> Result<()>,
    retired: &mut RetiredImages,
    expected: Option<&ImageReadSet>,
) -> Result<()> {
    let (retained, read_set) = observe_images(state, journal, &Cancellation::default())?;
    if let Some(expected) = expected {
        ensure!(
            &read_set == expected,
            "Cleanup images changed before retirement; inspect again"
        );
    }
    let (
        Some(retained),
        ImageReadSet::Present {
            modified: mut directory_modified,
            files: selected,
            ..
        },
    ) = (retained, read_set)
    else {
        return Ok(());
    };
    for (name, identity, modified, bytes) in selected {
        hook(PublicationPoint::RecoveryImageVerified)?;
        ensure!(
            retained.dir_metadata()?.modified()? == directory_modified,
            "Retained directory changed before retirement"
        );
        let file = native::open_file(&retained, &name)?;
        require_single_link(&file)?;
        ensure!(
            native::identity(&file)? == identity
                && file.metadata()?.modified()? == modified
                && file.metadata()?.len() == bytes,
            "Recovery image changed before retirement"
        );
        drop(file);
        let next_files = retired
            .files
            .checked_add(1)
            .context("Retirement count overflow")?;
        let next_bytes = retired
            .bytes
            .checked_add(bytes)
            .context("Retirement byte count overflow")?;
        retained.remove_file(&name)?;
        retired.files = next_files;
        retired.bytes = next_bytes;
        directory_modified = retained.dir_metadata()?.modified()?;
        hook(PublicationPoint::RecoveryImageRetired)?;
    }
    ensure!(
        retained.dir_metadata()?.modified()? == directory_modified,
        "Retained directory changed during retirement"
    );
    sync_directory(&retained)
}

fn require_single_link(file: &File) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            file.metadata()?.nlink() == 1,
            "Recovery image has another hardlink; preserve it"
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let mut information = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: file owns a live handle; information is a valid output buffer.
        let result = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut information) };
        ensure!(
            result != 0,
            "Cannot inspect recovery-image links: {}",
            std::io::Error::last_os_error()
        );
        ensure!(
            information.nNumberOfLinks == 1,
            "Recovery image has another hardlink; preserve it"
        );
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preparation {
    schema: u32,
    root: JournalBinding,
    operation: String,
    files: BTreeSet<String>,
}

pub(super) fn record_preparation(
    state: &Dir,
    root: &ProjectReadRoot,
    operation: &str,
    files: BTreeSet<String>,
) -> Result<()> {
    write_record(
        state,
        "retention.json",
        &Preparation {
            schema: 2,
            root: JournalBinding::capture(root.binding)?,
            operation: operation.into(),
            files,
        },
    )
}

// Call only with publication ownership. A matching journal supersedes this preparation
// descriptor: its copies may still be needed for recovery and must remain untouched.
pub(super) fn reclaim_preparation(state: &Dir, root: &ProjectReadRoot) -> Result<()> {
    let mut file = match native::open_file(state, "retention.json") {
        Ok(file) => file,
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    copy_bounded(
        &mut file,
        &mut bytes,
        JOURNAL_LIMIT,
        &Cancellation::default(),
    )?;
    drop(file);
    let record: Preparation = serde_json::from_slice(&bytes).context("Corrupt retention record")?;
    ensure!(
        record.schema == 2 && record.root.matches(root.binding),
        "Retention root or schema mismatch"
    );
    let journal = load_journal(state)?;
    if let Some(journal) = &journal {
        validate_journal(journal, root)?;
    }
    if !journal.is_some_and(|journal| journal.operation == record.operation) {
        reclaim(state, &record.operation, &record.files)?;
    }
    state.remove_file("retention.json")?;
    sync_directory(state)
}

pub(super) fn reclaim(state: &Dir, operation: &str, files: &BTreeSet<String>) -> Result<u64> {
    PortableRelPath::parse(operation, PathSyntax::ArtifactName)?;
    ensure!(operation.starts_with("op-"), "Invalid retention operation");
    for name in files {
        PortableRelPath::parse(name, PathSyntax::ArtifactName)?;
        let (kind, index) = name
            .split_once('-')
            .context("Invalid retained object name")?;
        ensure!(
            matches!(kind, "before" | "after" | "restore") && index.parse::<usize>().is_ok(),
            "Invalid retained object name"
        );
    }
    let retained = match state.open_dir_nofollow(operation) {
        Ok(directory) => directory,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    native::reject_reparse(&retained.try_clone()?.into_std_file())?;
    let mut bytes = 0u64;
    for name in files {
        match retained.symlink_metadata(name) {
            Ok(metadata) => {
                ensure!(
                    metadata.is_file() && !metadata.file_type().is_symlink(),
                    "Retained journal object is not a file"
                );
                retained.remove_file(name)?;
                bytes = bytes
                    .checked_add(metadata.len())
                    .context("Reclaimed byte count overflow")?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    sync_directory(&retained)?;
    drop(retained);
    // Unexpected objects block retirement; their presence never authorizes recursive deletion.
    state.remove_dir(operation)?;
    sync_directory(state)?;
    Ok(bytes)
}

/// Capture the original copy indices before restoration can reduce its change set.
pub(super) fn forward_images(changes: &[Change]) -> BTreeMap<String, Fingerprint> {
    let mut images = BTreeMap::new();
    for (index, change) in changes.iter().enumerate() {
        if let Some(before) = &change.before {
            images.insert(format!("before-{index}"), before.clone());
        }
        if let Some(after) = &change.after {
            images.insert(format!("after-{index}"), after.clone());
        }
    }
    images
}
