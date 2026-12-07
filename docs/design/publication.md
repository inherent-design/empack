# Publication and recovery

Native publication uses host-private recovery records to apply verified file changes. Callable types and signatures are defined in the [publication](../../crates/empack-lib/src/engine/publication.rs), [verification](../../crates/empack-lib/src/engine/verification.rs) and [recovery API](../../crates/empack-lib/src/engine/api/recovery.rs).

## Journaled publication and recovery

### Location and trust boundary

Keep the **authoritative operation journal in host-private application state**, bound to native project identity and publication operation ID, rather than trusting a file supplied inside a downloaded project. The exact OS state directory is selected by the platform adapter. Project-local continuation files may be discoverable hints, but loading one does not establish approval or authorize deletion.

Candidate/preimage storage needed for recovery has explicit retention and is not ordinary evictable cache. Protect host-state permissions, bound parsing, and bind records to the actual root identity. A same-user malicious native program is outside the security boundary, but a malicious imported project should not be able to manufacture a previously approved operation.

New publication journals use schema 6, adding retained-image fingerprints whose original copy indices survive a reduced restoration plan. Readers also accept schema 5 with persistent root/object identities. Creation journal schema 2 and preparation-retention schema 2 are unchanged. Unsupported or mixed formats refuse; readers do not reinterpret or delete them. Preserve incompatible interrupted-operation data and use an executable that supports it to resolve that operation before selecting new state. A format error does not establish that a project is unchanged or that retained recovery copies are disposable. Current-format restart, finish and restore retain their normal guarantees across device reassignment.

### Publication plan

There is no arbitrary `DeleteTree(PathBuf)` action. A forced import computes an explicit managed change set. Removing obsolete managed directories happens only after file-level changes, when owned emptiness is verified.

A receipt-producing document update is subject to the same protocol. Success counters are derived from verified published changes, not incremented immediately after a backend invocation.

### Retained recovery data

After verifying the target and durably marking its journal committed, the original publisher retires the operation's unneeded private before-, after-, and restore-images while it still holds the project publication lock. These are recovery staging, not an operator Undo inventory. Managed rollback instead uses separately retained release records and content. Uncommitted journals keep all required recovery images and block ordinary publication. The compact committed journal and receipt remain after payload retirement; no later publication is required to release the bulk copies. A subsequent publication still validates its predecessor before superseding that journal.

Before writing preimages or candidates, publication persists a separate bounded, root-bound preparation descriptor naming its owned operation and files. A retry can reclaim copies abandoned before journal intent. If the current journal names the same operation, it takes precedence and its recovery data remains protected. Unknown neighboring directories are ignored. Unexpected files inside an owned operation prevent retirement and descriptor replacement; cleanup never recursively deletes them or infers ownership from an `op-` prefix alone.

Retirement validates the complete declared image set before its first unlink: canonical membership, expected digest and length, native file identity, and single-link backing. Unknown members, unexpected types, corrupt images, or shared backing hold cleanup. Native identities and directory membership observations are checked again before each unlink. This is cooperative native-owner coordination, not protection from a hostile same-user program racing filesystem writes.

`PublicationReceipt.payload_retirement` records this invocation's cleanup observation separately from publication disposition. `retired` means the known selected set was discharged; `pending` includes the diagnostic and observed successful unlink counts and logical lengths. Those counts do not promise exclusive physical savings or survival across power loss. Human output retains a separate warning; the structured receipt carries the same diagnostic and exact partial counts. Cleanup failure after commit preserves the known publication success and warns against replaying the original write. Interrupted cleanup can reconcile the remaining set without rewriting the target. Legacy receipts omit the field; omission means unobserved, not retired. Directory creation has no private recovery-copy set and also omits it. Schema-5 inspection is read-only. Approved forward completion can retain schema 5; an approved direction change from an original schema-5 forward journal records schema-6 copy provenance before applying restoration. A schema-5 journal already in restoration may lack its original image mapping: recovery can complete while automatic cleanup holds those ambiguous copies. New schema-6 journals require a supporting 0.8.9 reader; downgrading to 0.8.8 cannot recover them.

Native tests exercise process interruption before and after retirement steps, active-recovery holds, equal-byte identity replacement, unknown members, corrupt/shared images, partial counts, and repeated cleanup. These component observations do not qualify a public store-wide prune command or durable global quota; those remain separate implementation and release gates.

Explicit settled-image cleanup prepares an opaque native read set under shared publication coordination. Execution consumes an engine-owned approved plan, reacquires exclusive coordination, and verifies the root, state directory, journal revision, complete membership, and each image identity again. Preview creates no missing state. This supplies `clean recovery` for a selected existing root; it does not authorize orphan-slot or store-wide collection. A private image plan never replays project publication. Cleanup receipts report successful unlink counts and logical bytes separately from the original publication disposition.

### Publisher interface

The engine reacquires the project lock, checks the root binding, hot-journal state, full relevant read set, and granted footprint, then admits publication of the verified candidate. A persisted marker or caller boolean cannot substitute for `VerifiedFileChange`. Native publication and staging are internal to the library; external callers use `Engine::prepare`, authorization, and `Engine::start`. Public receipts and recovery inspection expose evidence, not an alternate publication capability.

If the base changed, return a conflict before live mutation. Never silently publish against a new base. A new preparation may reuse retained verified content, but must re-plan and re-authorize any changed effects.

### New project roots

New-root publication accepts a verified, complete create-only file plan containing both authoring and lock documents. It stages one owned sibling directory and uses a no-replace rename; an occupied or replaced destination cannot be adopted merely because its bytes match. Recovery verifies the retained candidate's paths, contents, attributes and membership without rerunning tools.

New schema-2 creation journals retain persistent parent and candidate identities. The parent association is established before selecting the creation index, and the candidate association is durable before index intent. Original native labels remain physical storage addresses; read-only lookup verifies the persistent association and retains the original index, root-state directory and locks. It creates no state. Missing or inconsistent candidate associations and mixed identity formats refuse recovery rather than creating new authority from a journal.

Persistent journal evidence is separate from a fresh recovery approval: prepared recovery captures the live parent and candidate/root identities, rechecks them before effects, and refuses a stale native observation. A completed creation remains readable after ordinary project edits; it does not require its original file inventory to remain the current project inventory.

### Durable protocol

Use an explicitly versioned state machine:

```text
Prepared
  -> RecoveryDataDurable
  -> Applying(step)
  -> Applied
  -> VerifiedAfterPublication
  -> Committed
  -> RecoveryDataReclaimable
```

1. Under ownership, revalidate the base and freeze the final change list.
2. Create same-filesystem sibling candidate files for replacements. Retain originals or durable preimages required by the chosen recovery policy. Synchronize them and relevant parent directories as supported.
3. Persist the complete intended change list, before/after identities, root binding, operation identity, and recovery locations. Confirm that recovery data is durable **before** the first live change.
4. Apply each file change with expected-old checks. Synchronize the affected file/directory as required. Record completed progress durably.
5. Observe the resulting project and verify the planned postconditions. Mark the journal committed and persist a structured receipt.
6. Reclaim backups only after the committed receipt and retention policy permit it.

Crash between a file replacement and recording its progress is expected. On restart, compare the target with its before and after identities. A match to after means that step was applied; a match to before means it is pending. Neither match means external change or corruption and requires conflict handling, not blind overwrite.

A same-filesystem single-file replacement is a useful primitive. Replacing an arbitrary nonempty project directory is not a portable substitute: Rust's `rename` documentation includes cross-filesystem and destination-directory restrictions. [R13](https://doc.rust-lang.org/std/fs/fn.rename.html)

The journal gives recoverability, not all-at-once visibility across multiple files. All empack entry points check for an unfinished journal. Other tools may observe intermediate files unless they participate in coordination. Git's expected-old update discipline and SQLite's preimage-before-change ordering are references for these separate concerns, not evidence that empack inherits their transactions automatically. [R4](https://git-scm.com/docs/git-update-ref), [R8](https://sqlite.org/atomiccommit.html)

### Recovery policy

Prefer a deterministic roll-forward of a verified candidate when its source expectations and candidate data still hold. Restore before-images only where current files match the journal's own applied state; never overwrite a user's subsequent unrelated edit in the name of rollback. Restoration preparation reads and verifies every original image it will need to copy before requesting approval, using bounded, no-follow reads. It reports the operation, image role, target, and expected content on refusal without allocating restore scratch. A target already at its original state needs no copy; a corrupt or missing unused image therefore does not block a no-op restoration. Execution still reopens and verifies needed bytes after approval. A later change can refuse execution while leaving retained private scratch, and does not authorize replacing the target or declaring recovery complete. The newly added preparation reads honor the owning worker's cancellation token; publication effects retain their existing recovery-boundary cancellation policy.

Recovery reconciles file changes, not replay of arbitrary external installers. Staging subprocesses may be rerun in a new attempt before publication, but a journal should not re-execute unbounded external side effects because it lacks a completion marker.

Durability uncertainty is explicit. A file may have become visible even if directory synchronization or receipt persistence failed. Report `RecoveryRequired` with the operation ID; do not claim “nothing changed.” Filesystem/hardware assumptions and unsupported durability modes must be documented and exercised on supported platforms.

### Cancellation during publication

Before publication starts, cancellation can discard candidate work. During a bounded publication step, defer cancellation until the step reaches a recoverable durable boundary. If termination is forced, restart recovery remains authoritative.

Dropping a caller future must not drop the sole owner of an in-progress publication protocol. The engine-owned operation driver survives handle cancellation long enough to retire safely or leave a durable recoverable journal. A hard process exit remains a crash path, not an orderly cancel.

Previous successful artifacts remain until replacement is verified and ready for publication. Predictable preflight failures must not delete them. Build cleanup operates on staging by default; explicit user cleanup is a separate planned change.

### Read budgets

Source and artifact read sets retain separate limits. Verification checks the resulting files against every applicable capture group's budget before publication. The journal records those groups so recovery applies the same limits to prior and replacement bytes. A larger artifact allowance cannot widen source-file limits.

## Instance activation and rollback

### Private-state capacity

Cooperating 0.8.9 writers share one native private-state materialization owner. The current host policy admits at most 32 GiB of logical retained data, 250,000 entries, and 16,384 top-level namespaces. Inventory has separate one-million-entry and eight-directory-depth bounds; incomplete traversal, cancellation, counter overflow, or unsupported reservation evidence refuses a new write. It accumulates charges and namespace counts without retaining a list of every filename. Continuation inventory workers explicitly admit 28 file handles and at least 1 MiB of working memory; other publication inventory uses the host's larger blocking-worker profile. Every namespace and opaque leaf is charged, including pending stores and unrelated historical state. Symlinks are charged without following their targets. These are aggregate logical accounting limits, not exclusive APFS allocation or an OS-wide quota.

Before retention begins, admission recounts stored metadata and persists a root-bound peak reservation. It also observes available space and requires the requested logical growth plus a free-space margin of 5% of reported filesystem capacity, capped at 512 MiB. That observation is qualified by concurrency: unrelated programs can consume space afterward, filesystem allocation differs from logical lengths, and I/O failure still follows the normal recovery protocol. Legacy or external writers that do not participate in this ownership protocol cannot be given an aggregate quota guarantee.

Saved content stores carry opaque worker holds and their retained file-handle admission through their actual blocking writers. Losing a caller does not release capacity while a writer or backing handle remains. Explicit continuation cleanup also takes the existing common owner, so losing the observer's save guard cannot make a live backing disposable. Known worker completion recounts actual storage before retiring reservation metadata, including when the operation failed: partial/recovery data remains charged and the original operation error is preserved. Unexpected exits retain the reservation; a later exclusive owner reconciles observed charges after cooperating workers have retired, without deleting payloads or replaying project effects. Compact current/previous reconciliation records distinguish pending metadata removal from its observed completion. Corrupt, foreign, or changed canonical control records remain held for inspection. Noncanonical neighbors, including partial pre-admission temporaries, remain untouched and consume capacity; they do not acquire reservation or replay authority by existing.

Publication success is independent of a failed final accounting acknowledgement. Its structured receipt retains the known publication result and reports `storage_accounting_pending`; text output warns the caller to inspect state rather than replay the write. Explicit settled-image cleanup remains available without charging another payload copy. It does not collect global orphan state, delete live recovery, or turn a parsed journal into write authority.

The instance record participates in the verified publication footprint. A release is not activated until its selected inventory and instance state agree. Launch checks pending recovery before trusting a completed instance record. Preserve root identity and expected-old checks for client and server installations.

Committed publication copies are short-lived recovery storage. Retained release records and content needed for operator rollback have separate ownership and leases; reclaiming a journal must not evict them. Rollback is a new verified operation with current-file conflicts, not blind restoration of every historical byte.
