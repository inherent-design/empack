# Engine API

The engine exposes prepared, authorized operations and retained outcomes. Public clients submit typed requests rather than publishing caller-constructed file changes.

## Requests

| Request                      | Input                                                        | Required result                                            |
| ---------------------------- | ------------------------------------------------------------ | ---------------------------------------------------------- |
| Initialize / Import          | Authored values or normalized archive                        | Complete verified project, no early reset                  |
| Add / Remove                 | Logical selectors, sources and explicit policy               | Exact ownership changes and coherent intent/lock           |
| Sync                         | Intent and retained exact resolution                         | Satisfied intent without implicit upgrades                 |
| Update                       | Selected author roots                                        | Deliberately refreshed compatible resolution               |
| Sync (`Migration`)           | Captured revision and explicit runtime/replacement candidate | Verified intent, bindings and lock publication             |
| AdoptObserved                | Explicit observed content and identity evidence              | Verified document changes without hidden installation      |
| Build                        | Consumer recipes and choices                                 | Verified artifacts from one captured resolution            |
| InstallInstance              | Exact release, destination, side and choices                 | Completed instance and durable ownership record            |
| InstallInstance (`Apply`)    | Instance and explicit release/subscription                   | Complete verified transition and retained previous release |
| InstallInstance (`Repair`)   | Last completed release and choices                           | Restored required content without advancing release        |
| InstallInstance (`Rollback`) | Retained completed release                                   | Managed rollback with user-change conflicts preserved      |
| Inspect / Recover            | Native root and operation identity                           | Read-only classification or approved finish/restore        |
| Clean                        | Explicit owned storage category                              | Scoped retirement preserving active leases and recovery    |

CLI normalization produces these requests. Launcher integration uses the instance requests; it never executes an alternate mutation path.

Author `UpdateRequest` and `InstallInstanceRequest` do not share implicit version-selection policy. Instance installation, launcher hooks, repair, choice changes and rollback use explicit `InstanceAction` values.

Subscription previews report the previously recorded channel floor separately from the candidate record; this fact grants no authentication or execution authority. Remote release selection requires the selected durable floor and checks it before and after acquisition.

Signed local envelopes remain bound to the current enrollment and recorded offer. `LaunchInstanceRequest` selects a local executable; its optional server mode uses the completed release's typed entry point.

`SubscriptionRequest` enrolls or replaces trusted keys and records authenticated channel observations. `StageReleaseRequest` stages verified signed release files locally.

`CreateChannelRequest` verifies their hosted immutable inputs before creating the signed local channel file; neither request uploads files. `AcknowledgeStoppedRuntime` clears captured runtime recovery evidence only after the operator's explicit stopped-process assertion.

Read-only `ProviderCatalog::assess_updates` returns policy, compatibility and upstream observations with a separate joint closure result. It does not create an execution grant. Runtime migration uses `SyncRequest::Migration` and the ordinary preparation and publication lifecycle; see [assessment and migration](assessment.md).

## Lifecycle

```text
Engine.prepare(Request)
  -> Result<Preparation::Ready(PreparedOperation) | Preparation::NeedsInput(PreparationContinuation)>
PreparedOperation.authorize(ExecutionGrant)
  -> ApprovedOperation
Engine.start(ApprovedOperation)
  -> OperationHandle
OperationHandle.wait()
  -> Arc<OperationOutcome<ExecutionOutcome>>
```

The request, prepared plan, grant and execution carry operation and attempt identity. Private proof values cannot be decoded from project JSON or constructed by toggling public fields. Replanning after changed inputs invalidates the previous grant. The owning runtime survives a dropped UI handle until work retires or reaches a durable recoverable boundary.

## Capability boundaries

| Implementation                                    | Capability                                                               |
| ------------------------------------------------- | ------------------------------------------------------------------------ |
| `ProviderCatalog`                                 | Resolve selectors, exact pins, file roles and required evidence          |
| `HttpAcquisition`                                 | Bounded content and publisher-metadata transfer through transport policy |
| `PublisherTrust`                                  | Authenticate exact envelopes against explicitly enrolled keys            |
| Subscription operations                           | Bind trust, channel identity and durable sequence observations           |
| `ProjectReadRoot` and `NativeSnapshot` (internal) | Capture root-bound observations and immutable read sets                  |
| `AcquiredContent`                                 | Retain verified bytes and their original source evidence                 |
| Consumer adapters                                 | Project a complete inventory into a representable artifact               |
| `PreparedServerRuntime`                           | Retain official runtime/installer outcomes and typed launch requirements |
| Instance planning and launch leases (internal)    | Bind launch/update ownership to one native instance                      |
| `Publisher` (internal)                            | Publish verified changes and recover interrupted operations              |
| Application hosts                                 | Present decisions and construct exact operation grants                   |

Internal file plans, snapshots and publishers are not alternate public mutation entry points. A test adapter must declare weakened guarantees rather than inheriting success defaults for locking, verification or root confinement.

## Decisions and continuation

Decisions cover selector ambiguity, explicit file roles/placements, optional groups, consumer conversion, local conflicts, publisher trust and manual acquisition. Answers bind to the relevant revision and input identity. Headless execution fails with named unresolved decisions instead of selecting an arbitrary candidate.

Continuation retains the exact request, selected release/resolution, assertions, verified associations and root/read-set binding. It is not replayable authorization. Resume validates saved content, detects staleness and obtains a new grant. Preview never deletes stale continuation or updates subscription state.

Instance previews and receipts carry `release_version` from the planner's effective release. `instance ensure` may keep an active release newer than its bootstrap input; hosts present the prepared selection rather than relabeling that input as the installed version.

Instance preparation exposes missing logical file keys, exact SHA-256 addresses and byte counts in `InstancePreview.manual`. A provider can also discover restricted content during approved acquisition; `ExecutionInput.instance_requirements()` reports those obligations.

Build obligations use `ExecutionInput.requirements()`. The single-consumer continuation retains verified inputs.

`Engine::resume_instance_files` accepts explicit key-to-file associations, verifies the bytes and captured base, and produces a new plan requiring fresh approval. An empty or incomplete response remains `NeedsInput`; it does not silently retry a known restricted download or publish the available subset.

`Engine::suspend_instance` explicitly retains a pending recipe and verified content. `resume_saved_instance` reconstructs it against the current native root and returns a new preparation plus an opaque saved-record observation.

Subscription envelopes are authenticated again against current enrollment and time. Library callers using external publisher trust must supply a fresh authenticated selection for the same release.

`observe_pending_instance` can select stale or invalid records without decoding them; `discard_pending_instance` removes only the exact observed bytes. Successful activation and subsequent pending-record cleanup have separate outcomes.

## Outcomes and diagnostics

| Outcome                      | Meaning                                                                         |
| ---------------------------- | ------------------------------------------------------------------------------- |
| Completed                    | Verified postconditions and durable completion receipt                          |
| PartiallyCompleted           | Explicit independent author groups or scoped maintenance; receipt names effects |
| NeedsInput                   | No activation; exact unresolved input remains resumable                         |
| FailedBeforePublication      | Live managed state unchanged                                                    |
| InterruptedBeforePublication | Cancellation retired work before live publication                               |
| ExecutionUncertain           | Worker or runtime retirement is unconfirmed; inspect recovery before retrying   |
| RecoveryRequired             | Live effects may exist; operation identity and recovery route are retained      |

Public diagnostics carry stable code, phase, affected logical object, expected and observed values, effect classification and recovery action. Internal contextual error chains remain available but cannot determine status by string matching. Secrets, authenticated URLs and credentials are redacted. Cache-only admission or storage failure does not fail otherwise valid authoritative work; cancellation, changed staged bytes and integrity failures still propagate.

After terminal publication, `OperationHandle::terminal_details()` provides an immutable retained driver result and all joined-worker faults. The headline outcome variants stay compatible: an ordinary driver failure wins, otherwise a worker fault prevents success, with the last worker fault taking priority over a driver panic.

Returned values and original causes remain accessible independently of that headline, including after registry eviction. A fault from an earlier explicit scope retirement cannot disappear during the supervisor's later close.

Retained results keep their existing resource reservations until their last reader releases them; they provide no execution grant.

Diagnostics optionally add `runtime_failures`, an ordered list of safe `driver` or `retirement` phases and stable runtime codes. Empty lists are omitted, and old records without the field decode as empty.

Human output derives from the same facts and excludes arbitrary panic payloads. The CLI preserves known receipts or original service errors when another worker fails, reports observed completed effects before its failure, and avoids saving a new continuation under that failed retirement.

Such faults are general failures, including when cancellation also occurred. This does not turn a known completed publication into an unconfirmed publication or certify that an unrelated native process has stopped.

Initialization's completion count describes the publication's file changes, including writes and removals. It is not the number of files in the final project. The receipt's `changed_files` field and the preceding per-file plan keep their existing meanings.

## Host responsibilities

The executable owns Tokio, Ctrl-C, process exit and terminal restoration. It creates the command session and shares its progress owner with logging before dispatch.

The application's `execute_command` adapter validates configuration and creates a new session; `execute_invocation` dispatches through a caller-owned session. Sessions carry invocation paths, user configuration and narrow services.

Independent embedded sessions must not inherit the first session's display or error configuration. Progress is bounded and lossy; completion is retained independently of subscribers.

Workers report local reading, cache writes, server preparation/installer execution, archive creation and verification, instance staging, native publication, recovery and cache cleanup through the existing observation sink. A new phase replaces the previous download or checking message; these observations grant no execution authority and do not claim completion or invented totals.

After all retained workers retire, terminal completion clears the work observation and permanently closes that operation's sink before notifying observers. Escaped callbacks cannot revive progress, including after registry release; the retained terminal result remains available independently.

Progress is still a coalesced latest value, not an ordered event stream.

`LaunchInstanceRequest` carries an absolute host-selected program and native arguments. `LaunchInstancePreview` identifies the completed release and executable.

An exact-plan grant must separately permit `run_runtime`; allowing installers does not permit runtime launch. `LaunchInstanceReceipt` retains the process exit status.

The engine owns process supervision and the instance lease independently of the caller's handle. Release and channel documents cannot construct launch requests.

Unconfirmed runtime retirement produces `runtime-recovery-required` in the execution phase with required recovery. It is distinct from uncertain file publication and ordinary cancellation. Hosts route it to stopped-process confirmation and `instance recover-runtime --acknowledge-stopped`; replaying a publication journal does not clear runtime ownership evidence.
