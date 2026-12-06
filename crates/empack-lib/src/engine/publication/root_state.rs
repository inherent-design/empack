//! Stable associations retain the physical directory containing native coordination.
use super::*;
const ASSOCIATION: &str = "root-identity.json";
const ASSOCIATION_LIMIT: u64 = 1024;
// Bound the candidates for this physical identity, not unrelated projects,
// creation indexes, or completed history in the shared host directory.
const LOOKUP_MATCHES: usize = 4096;

#[cfg(test)]
pub(super) fn initialization_checkpoint(name: &str, point: &str) {
    if name == ASSOCIATION
        && std::env::var("EMPACK_TEST_ROOT_ASSOCIATION_POINT").as_deref() == Ok(point)
    {
        // Abrupt process retirement intentionally skips Rust cleanup. This hook
        // exists only in the native unit-test executable, never the product.
        std::process::exit(86);
    }
}

/// Coordinates for records we cannot safely associate with a project. They grant
/// no read, adoption or recovery authority over the records themselves.
#[derive(Debug)]
pub struct UnassociatedState {
    pub project: std::path::PathBuf,
    pub records: Vec<std::path::PathBuf>,
}
impl std::fmt::Display for UnassociatedState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(
            f,
            "Saved operations cannot be matched safely to this project"
        )?;
        writeln!(f, "Project: {:?}", self.project)?;
        for path in self.records.iter().take(3) {
            writeln!(f, "Missing directory identity: {path:?}")?;
        }
        if self.records.len() > 3 {
            writeln!(
                f,
                "And {} more saved record directories",
                self.records.len() - 3
            )?;
        }
        f.write_str("Keep these records; they may contain unfinished changes. Use the empack version that created them to inspect that work before retrying; this version cannot adopt them safely.")
    }
}
impl std::error::Error for UnassociatedState {}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Association {
    schema: u32,
    persistent: [u8; 32],
    original: Binding,
}
fn read(directory: &Dir) -> Result<Option<Association>> {
    let mut file = match native::open_file(directory, ASSOCIATION) {
        Ok(file) => file,
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    copy_bounded(
        &mut file,
        &mut bytes,
        ASSOCIATION_LIMIT,
        &Cancellation::default(),
    )?;
    let association: Association =
        serde_json::from_slice(&bytes).context("Corrupt native root association")?;
    ensure!(
        association.schema == 1,
        "Unsupported native root association schema"
    );
    Ok(Some(association))
}
/// Only this version's empty publication lock is non-authoritative initializer state.
/// Unknown names, payload bytes, symbolic links/reparse objects and recovery/runtime records stay held.
fn uninitialized_control_only(directory: &Dir) -> Result<bool> {
    for entry in directory.entries()? {
        let entry = entry?;
        if entry.file_name() != "operation.lock" {
            return Ok(false);
        }
        let metadata = directory.symlink_metadata(entry.file_name())?;
        if !metadata.is_file() || metadata.len() != 0 {
            return Ok(false);
        }
        // A reparse object must not become a control-file observation.
        let file = native::open_file(directory, "operation.lock")?;
        if file.metadata()?.len() != 0 {
            return Ok(false);
        }
    }
    Ok(true)
}
fn matches(association: &Association, name: &str, root: &ProjectReadRoot) -> Result<bool> {
    ensure!(
        binding_key(&association.original)? == name,
        "Native root association moved to another state directory"
    );
    let persistent = root
        .binding
        .persistent
        .context("Filesystem lacks persistent identity to verify its native state association")?;
    Ok(association.persistent == persistent)
}
impl Publisher {
    /// Read-only discovery never creates an association, lock or directory.
    pub(super) fn find_project_state(&self, root: &ProjectReadRoot) -> Result<Option<Dir>> {
        Ok(self
            .resolve_project_state(root)?
            .map(|(_, directory)| directory))
    }
    /// Retain only root identity, under publication coordination, before saving host work.
    /// This creates no project mutation or execution authority.
    pub(in crate::engine) fn retain_root_association(&self, root: &ProjectReadRoot) -> Result<()> {
        if let Some(owner) = self.admit_storage(
            crate::engine::retained_cleanup::budget::Purpose::RootAssociation,
            super::storage_budget::metadata_charge(),
            2, // Canonical slot and a temporary host-level metadata file at peak.
            &Cancellation::default(),
        )? {
            return owner.metadata(|publisher| publisher.retain_root_association(root));
        }
        self.project_state(root)?;
        root.check_binding()
    }
    /// An association's opaque original key remains bound to this live root.
    pub(in crate::engine) fn bound_root_key(&self, root: &ProjectReadRoot) -> Result<String> {
        match self.resolve_project_state(root)? {
            Some((key, _)) => Ok(key),
            None => root_key(root),
        }
    }
    fn resolve_project_state(&self, root: &ProjectReadRoot) -> Result<Option<(String, Dir)>> {
        root.check_binding()?;
        let current = root_key(root)?;
        let (_, suffix) = current
            .strip_prefix("project-")
            .context("Invalid native root key")?
            .split_once('-')
            .context("Invalid native root key")?;
        let suffix = format!("-{suffix}");
        let mut selected = None;
        let mut unresolved = Vec::new();
        let mut matches_seen = 0;
        for entry in self.host.entries()? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !name.starts_with("project-") || !name.ends_with(&suffix) {
                continue;
            }
            ensure!(
                matches_seen < LOOKUP_MATCHES,
                "Native state lookup exceeds matching identity limit"
            );
            matches_seen += 1;
            // Never follow links while searching another root's private state.
            let directory = self
                .host
                .open_dir_nofollow(name)
                .with_context(|| format!("Cannot inspect native state directory {name}"))?;
            native::reject_reparse(&directory.try_clone()?.into_std_file())?;
            let association = read(&directory).with_context(|| {
                format!(
                    "Cannot read saved operation association {:?}",
                    self.location.join(name).join(ASSOCIATION)
                )
            })?;
            match association {
                Some(association) => {
                    if !matches(&association, name, root)? {
                        ensure!(
                            name != current,
                            "Native state directory belongs to another persistent root"
                        );
                        continue;
                    }
                    ensure!(
                        selected.is_none(),
                        "Multiple native state directories claim this persistent root"
                    );
                    selected = Some((name.to_owned(), directory));
                }
                None => {
                    // An empty directory/lock can remain if a current writer
                    // exits before retaining its association. It carries no
                    // journal or runtime authority and is safe to initialize.
                    let empty = uninitialized_control_only(&directory)?;
                    if name != current || !empty {
                        unresolved.push(self.location.join(name));
                    }
                }
            }
        }
        unresolved.sort();
        ensure!(
            unresolved.is_empty(),
            UnassociatedState {
                project: root.selected().into(),
                records: unresolved,
            }
        );
        root.check_binding()?;
        Ok(selected)
    }
    pub(super) fn associate_project_state(
        &self,
        state: &Dir,
        root: &ProjectReadRoot,
    ) -> Result<()> {
        root.check_binding()?;
        self.associate_identity(state, root.binding)?;
        root.check_binding()
    }
    /// Observe through the existing owning candidate handle; do not retain another
    /// Windows capability across the no-replace directory rename.
    pub(super) fn associate_owned_directory(&self, state: &Dir, directory: &Dir) -> Result<()> {
        let identity = native::directory_identity(directory)?;
        self.associate_identity(state, identity)?;
        ensure!(
            native::directory_identity(directory)? == identity,
            "Creation candidate changed while retaining its identity"
        );
        Ok(())
    }
    fn associate_identity(&self, state: &Dir, identity: ObjectIdentity) -> Result<()> {
        let persistent = identity.persistent.context(
            "Filesystem lacks persistent object identity; native state association is unsupported",
        )?;
        let check = |association: Association| -> Result<()> {
            ensure!(
                association.persistent == persistent,
                "Native state association belongs to another root"
            );
            Ok(())
        };
        if let Some(association) = read(state)? {
            return check(association);
        }
        let _lock = lock(state)?;
        if let Some(association) = read(state)? {
            return check(association);
        }
        ensure!(
            uninitialized_control_only(state)?,
            "Unassociated native state contains data; keep it and inspect it with the version that created it before retrying"
        );
        // A partial record must not make this canonical project slot look like
        // unassociated recovery evidence. Keep scratch outside the slot and
        // publish the complete original-format association under its existing lock.
        // Abruptly abandoned scratch stays retained/charged; it is not authority.
        write_record_from(
            &self.host,
            state,
            ASSOCIATION,
            &Association {
                schema: 1,
                persistent,
                original: identity.into(),
            },
        )
    }
}
/// A journal's physical address must retain the candidate proof established before intent.
pub(super) fn check_association(
    state: &Dir,
    original: &Binding,
    persistent: &[u8; 32],
) -> Result<()> {
    let association =
        read(state)?.context("Creation state lacks its retained candidate association")?;
    ensure!(
        association.original == *original && association.persistent == *persistent,
        "Creation state association differs from its journal"
    );
    Ok(())
}
