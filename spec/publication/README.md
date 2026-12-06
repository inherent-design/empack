# Publication, custody, and retirement

The maintained reservation model now distinguishes actual stored bytes, one admitted peak, claim identity, and physical worker holds. General Lean theorems cover single-owner admission, bounded peaks, materialization without double charging, stale-token/live-worker refusal, repeat-release refusal, observer loss, and reconciliation preserving freshly observed actual charges. Bend has an independent typed owner projection and twelve additional authored cases. These models do not prove native inventory completeness, persistent identity, kernel locking, filesystem durability, or Rust refinement.

The current Rust implementation integrates common private-state admission with publication, creation, recovery, saved build/import/synchronization/instance continuations, root association, and runtime evidence. Native tests separately exercise reservation persistence, observer versus worker lifetime, record replacement, corrupt/foreign holds, inventory bounds, restart accounting, and publication refusal/plateau behavior. The expanded storage requirement remains partial until its crash windows, exact ordinary CLI, feature, and platform gates are qualified.

This desired 0.8.9 contract is pending production qualification. It expands the earlier bounded subscription and migration models; it does not claim that Rust, the OS, or existing journals already implement these guarantees.

The original owner binds a prepared operation to the exact root incarnation, attempt, selected read set, validated original/target bytes, destination, and supported formats. Preparation and a parsed journal are evidence, not write authority. Publication, observed persistence, acknowledgement, consumer application, worker retirement, and payload discharge remain separate facts. Cancellation cannot turn an entered effect into an unattempted one.

## Payload needs

Unresolved forward replacement retains its verified candidate. If exact target bytes are already present, finishing does not require rereading an unused candidate. Unresolved restore retains its verified original. Current installations, rollback, pending work, readers/workers, recovery, and unknown coverage retain actual obligations. A historical receipt/hash alone does not pin raw bytes. Settled owners discharge unneeded custody and promptly retire eligible private before-, after-, and restore-images while retaining compact truthful outcomes.

Retirement uses current owner locks, exact file identities and read sets, complete retaining-root coverage, and fresh admission. Changed, foreign, unsupported, ambiguous, or still-needed data is held. Partial cleanup is reported separately from known publication success. The maintained models now cover successful phase discharge without dropping independent pins, plus arbitrary selected partial retirement that preserves roots, coherence, and receipts. These general laws do not prove the Rust filesystem adapter. Repeated cleanup is idempotent; a failure or lost acknowledgement requires reconciliation rather than blind replay. Legacy schemas and creation indexes need explicit compatibility checks. Do not mass-migrate the host store during ordinary verification.

## Bounds and progress

Charge actual stored bytes, metadata/history entries, and worst-case operation reservations before effects. In-memory handle counts are a separate limit. Charges and obligations survive restart and concurrent admission. Exhaustion either retires already eligible settled payloads under the same owner or refuses before effects with actionable capacity facts. Select concrete finite defaults from measured pack-scale consumers, not ReForm's text-history defaults.

Root lookup must be independent of unrelated global operation count. Enumeration reports incompleteness rather than absence. Compact history and physically retained payloads have separate policies and accounting. Collection safety does not establish collector invocation or eventual removal; progress claims require explicit fairness, available filesystem operations, and released obligations.

## Proof and implementation obligations

| Boundary       | General law or native observation                                                                                                   |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| Complete roots | Admitted retirement preserves current, rollback, recovery, pending, and worker/reader references; unknown coverage refuses          |
| Payload phase  | Before-forward needs its candidate; already-target completion does not; restore keeps needed originals                              |
| Discharge      | Settled owner drops only unneeded custody, preserving receipts and independent application outcomes                                 |
| Idempotence    | Repeated retirement has no extra effect; partial failure retains exact remaining work                                               |
| Admission      | Stored charges plus reservations remain within finite bounds; no underflow, double release, or uncharged restart                    |
| Progress       | Eligible finite work decreases under successful retirement steps; eventual removal is conditional on explicit fairness/availability |
| Concurrency    | Root publication and reclamation share admission; stale snapshots and new readers cannot justify deletion                           |
| Recovery       | ORIGINAL/TARGET/OTHER/MISSING reconciliation preserves uncertainty and never manufactures approval                                  |
| Compatibility  | Foreign/unknown/schema-invalid state holds; unrelated history cannot defeat exact root lookup                                       |
| Refinement     | Independent production/public-command traces justify abstract witnesses; models do not implement identity, crypto, or OS durability |

Preserve the historical `common/Lifecycle.lean` safety/GC laws and `applications/empack/Recovery.lean` needed-candidate and exact-basis cases as attributable evidence in rules. Preserve `RootState.lean/every_entry_counts_before_filtering` as a negative control. New maintained Empack models extend discharge, accounting, and progress; do not rewrite historical observations as future behavior. Subscription exact-floor and incoming-advancement proofs remain independent gates.

The implemented ReForm reference is main `3200a2103edbf363247d904a0c0c77f5aadecbd4`: original owners, prepared exact observations, typed persistence/application receipts, conditional writes, and cooperative cancellation with real drain. Its proposed 0.7.0 journal, reservation, reconcile/resume, and restore-hold design is design input, not qualified native implementation. Empack retains its own Rust owners, limits, formats, and verification registry; no Java dependency or universal transaction framework is introduced.
