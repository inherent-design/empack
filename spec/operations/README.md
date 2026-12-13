# Operation observations

The [Lean contract](Contract.lean) proves eighteen general laws, including preservation through an arbitrary list of late callbacks and conservation of every fault across retirement passes. The [Bend model](Contract.bend) checks eleven independent laws.

Progress is a coalesced latest observation; it carries neither publication authority nor proof of worker retirement. Once the owner admits terminal completion, callbacks cannot revive work or replace the retained result.

The model's natural numbers stand for opaque observations, returned values, and causes, not paths, worker identities, or serialized API values.

The owning Rust runtime closes its shared progress cell only after joining retained workers and before publishing terminal status. The real asynchronous `escaped_progress_reporters_cannot_present_work_after_terminal_completion` test retains a callback outside its scope, observes live phase changes, completes the driver, invokes late callbacks before and after registry release, and checks the same retained result Arc. Existing dropped-handle, blocked file-owner, panic, shutdown, and stale-attempt tests retain their independent ownership assertions.

Run `python3 scripts/verify.py specifications --output target/verification-specifications` with the pinned Lean and Bend tools. This checks the general laws; it does not run Rust or establish scheduler, filesystem, process, or power-loss refinement. The native test and final product/platform gates remain separate. There is no new event stream or public status variant.

The terminal model keeps three distinct observations: the driver result, the complete list of worker faults, and a compatible headline. An ordinary driver failure takes headline priority.

Otherwise, the last recorded worker fault supplies the failure headline; a driver panic remains the fallback when workers report no fault. A returned value remains in the terminal record even when a worker fault prevents success.

Retirement appends new faults instead of erasing earlier faults when the supervisor closes an already-retired scope. Lean proves preservation and fault-count conservation over arbitrary lists; Bend separately checks preservation of the complete driver/fault projections and the selected priority laws.

These are result-combination laws, not a claim that any worker actually stopped.

The runtime publishes immutable `TerminalDetails` before terminal notification. Existing exhaustive `OperationOutcome`, `OperationStatus`, and `RuntimeError` variants remain unchanged.

Real native tests reproduce both a dropped driver value and a CLI service error lost during a worker panic, then check the correction. Additional tests cover two worker faults with driver success/failure/panic, explicit retirement followed by supervisor close, observer retention after registry eviction, and a returned output whose reservation stays charged until its last reader releases it.

The host retains original typed causes and successful service values, preserves observed native effects and neighbors, and reports retirement faults separately rather than turning them into cancellation exit 130. No new continuation is saved on a failed retirement path.

The optional diagnostic `runtime_failures` field contains only stable phase/code facts; old records without it still decode.

Historical late-write and compound-failure observations remain attributed in [adoption.json](../adoption.json). No Rust decoding, scheduler, arbitrary process, power-loss, or end-to-end receipt refinement follows from these algebraic laws. The native fault fixtures and final product/platform qualification remain independent evidence.
