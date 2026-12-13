# Installed-instance lifecycle

An instance installs exact published releases while preserving player and operator state. Author dependency resolution does not run implicitly during an update.

## Consumer layout

The completed record binds a fixed content layout: `game/` for native instances or `.minecraft/` for Prism. `instance install --layout prism` selects the latter; subsequent installation, repair and rollback retain it. Changing layout requires a separate installation rather than moving ownership implicitly.

Prism prefers `minecraft/` if that directory exists. The Prism layout therefore requires its absence and binds that absence through publication.

An owned `.empack-layout` marker keeps the selected game directory present even for an empty release. A release cannot overwrite this marker or the `.empack-consumer` input directory.

Prism game/loader components follow the exact release runtime; unrelated components and icons remain user-owned. [Prism directory selection](https://github.com/PrismLauncher/PrismLauncher/blob/develop/launcher/minecraft/MinecraftInstance.cpp)

`instance ensure RELEASE --sha256 ID` is the consumer entry point. It installs the initial snapshot when no completed record exists.

Otherwise it verifies and repairs the active release with saved choices; it cannot replay the original package over a later update. The initial descriptor must name the same pack.

Prism preparation verifies the current component profile against the active release; other consumers also require the initial runtime to match. A runtime change requires updating the consumer integration before launch.

Preparation failure returns an error and grants no permission to start the game.

Managed Prism exports use `PreLaunchCommand` and `WrapperCommand` to invoke the included bootstrap with `prepare.json` and `launch.json`. The native launch record delegates `instance launch --java-runtime --` with the selected instance root.

Prism supplies its selected Java executable and arguments after the wrapper's arguments. Empack inherits the console streams, including Prism's launch protocol on stdin, and holds the instance lease for that process lifetime.

Java selection, Minecraft libraries, authentication and launcher components remain Prism's responsibility. [Prism wrapper execution](https://github.com/PrismLauncher/PrismLauncher/blob/develop/launcher/minecraft/launch/LauncherPartLaunch.cpp)

Reference-delivery server scripts prepare the snapshot before invoking `instance launch` with the selected Java executable and recipe arguments. The engine sets the game working directory; the script remains at the instance root.

Failed preparation prevents process startup, and a failed runtime produces a failing launch command. Bundled snapshot scripts and Prism exports remain independently runnable without empack.

User-supplied launcher configurations are preserved as user input; the generated integration's guarantees do not certify arbitrary replacement scripts.

## State transitions

```mermaid
stateDiagram-v2
  [*] --> Uninstalled
  Uninstalled --> Prepared: select release and choices
  Installed --> Prepared: update or repair
  Prepared --> WaitingForInput: conflicts or manual content
  WaitingForInput --> Prepared: revalidate decisions and inputs
  Prepared --> Staged: authorize and verify acquisitions
  Staged --> Publishing: acquire instance lease and revalidate
  Publishing --> Installed: verify files and commit record
  Publishing --> RecoveryRequired: interruption or uncertain durability
  RecoveryRequired --> Installed: finish or restore verified state
  Installed --> Running: launch lease
  Running --> Installed: process retirement
```

Preparation failure keeps the last completed installation. A pending publication blocks launch. An engine lock alone cannot stop a manually launched game; managed launch holds an instance lease until the process retires. Launcher integrations must either provide equivalent coordination or refuse updates while execution cannot be safely established as stopped.

## Three-way file decisions

`previous` is the last installed baseline, `current` is captured native state, and `incoming` belongs to the authenticated selected release after side/choice projection. Comparisons include content, size and supported permission attributes.

| Previous  | Current                                          | Incoming           | Decision                                                      |
| --------- | ------------------------------------------------ | ------------------ | ------------------------------------------------------------- |
| *none*    | Absent                                           | Managed file       | Create                                                        |
| *none*    | Any file                                         | Managed file       | Unowned collision, even if bytes match                        |
| Managed A | A                                                | B                  | Replace A with verified B                                     |
| Managed A | B                                                | B                  | Retain matching desired bytes and accept B after verification |
| Managed A | Changed C                                        | B or absent        | Conflict; retain C                                            |
| Managed A | Absent                                           | B                  | Restore required content                                      |
| Managed A | A                                                | Absent             | Remove exact unchanged file                                   |
| Managed A | Absent                                           | Absent             | No file mutation; retire ownership                            |
| Any       | Regular file                                     | Seed               | Preserve existing user bytes                                  |
| Any       | Absent                                           | Configuration seed | Create an independent initial default                         |
| Seed      | Regular file or absent                           | Managed            | Explicit ownership decision required                          |
| Seed      | Any file or absent                               | Absent             | Preserve user state and retire seed tracking                  |
| Any       | Directory/link/unsupported kind at selected file | File or removal    | Reject unsafe shape                                           |

An absent dependency in author intent is not sufficient evidence to remove shared requirements. Conversely, an exact instance inventory and prior owned baseline can justify retiring files absent from the next complete release.

## Configuration and mutable data

Managed configuration changes use the same three-way comparison as other files. There is no automatic text merge based only on filename extension. A conflict offers preserve, replace or a separately verified merge result. Replacing requires exact observed-byte authorization.

Conflict reports retain the observed installed path, release-relative destination, reason, file presence and incoming policy, plus the selected operation. The application explains those facts and offers only choices valid for that observation.

A missing former seed has no file to preserve or merge; explicitly accepting the incoming managed file creates it and adopts managed ownership. An unchanged former seed still requires an ownership decision.

Conflict facts and available choices do not grant permission to write.

`--preserve PATH` and `--replace PATH` resolve named conflicts using paths relative to the game directory. Preparation captures the current bytes and permissions; publication rejects changes after that capture. A decision naming an unrelated file, a duplicate decision or a directory cannot authorize mutation. `--replace` also restores publisher content over a previously accepted local deviation.

Preserving a managed file records a local override with both the selected publisher identity and the accepted local identity. Repair and launch accept that exact local baseline without claiming source authenticity for it.

A later edit or a changed incoming publisher baseline requires a fresh decision. When a release retires the entry, the local file stays as user content and its override record retires.

`instance inspect` reports these deviations. Preview never records a decision.

`--merge PATH=FILE` selects a separately prepared local merge result for a managed file. The first `=` separates the destination from the supplied file; a destination containing `=` cannot be expressed with this CLI form.

Empack captures its content address and size, verifies it into owned staging, and applies the incoming file's permission policy. Publication binds the exact old instance observation and records the merged bytes as a local override.

The retained publisher descriptor and source assertions remain unchanged. A missing, linked or directory-valued merge source fails; a competing `--file` association for the same logical file is ambiguous and fails.

This command verifies selected bytes, not the semantic correctness of the user's merge algorithm.

Initial configuration files are independent seeds. World templates carry an explicit `world_root` in each portable release member, derived from the world content's member-relative placement. This supports custom destinations; directory spelling is not the ownership model. Conventional source world trees are normalized to the same explicit release representation.

Before per-file planning, the instance checks each world group. Only an absent, never-initialized root may receive the initial tree.

Any existing root is treated as player-owned, even if it is empty or lacks a release member. Completed instance state retains `initialized_worlds` across updates, repair, choice changes and rollback, including releases that omit the world.

Deleting a member or the entire root does not authorize re-seeding. Protected subtrees are excluded from both acquisition and native member observation; new release files cannot fill holes.

A newly initialized root's absence is revalidated before publication. When a previously managed file becomes part of a protected world, its saved local-override record is retired with the managed ownership; its bytes stay untouched.

Overrides outside that world retain their existing authority and validation.

Existing worlds, saves, logs, player preferences and runtime-generated data are excluded from ordinary release replacement and rollback. New releases cannot change a seed to managed ownership without an explicit local decision.

## Update and repair

Update selects a published release under the configured authority. Repair restores the recorded release and choices without advancing a channel or resolving newer provider files. Both reacquire exact missing content and verify original assertions. A provider URL refresh may not change exact selection or expected bytes.

Missing manual downloads retain a bounded continuation record outside disposable cache, bound to release, instance, choices, original assertions and observed base. Resuming revalidates all bindings and prepares a new operation for authorization.

The host stores `pending-instances` records and verified `pending-instance-content` separately from disposable cache. Retention uses the shared continuation cleanup lock; content remains protected while any record in that category exists.

Records contain no original host file paths or execution grant. Accepted merge bytes remain local deviations, and subscription envelopes retain their authentication context.

Saved records use persistent filesystem fingerprints for the observed base. Unsupported schemas or incompatible fingerprint formats are rejected without discarding saved input.

A persistent fingerprint does not replace live observation checks or fresh approval. `pending resume ID --file KEY=PATH` supplies remaining exact inputs.

`pending discard ID` conditionally removes an observed record, including an invalid or stale record; it does not touch installed game files.

## Rollback and retention

Managed rollback selects a previously completed release and uses the same conflict checks. It never rewinds played-world data.

Previous release descriptors and any required rollback content have explicit retention leases; a short-lived publication journal is not the release history store. Completed records retain authenticated asset directories keyed by release identity.

Repair and rollback use those locations even when a channel changes or its keys are revoked, while still verifying the exact retained descriptor and original content assertions. A saved location cannot select a newer release or regain revoked update authority.

Unavailable retained content is a reported acquisition obligation, not permission to guess or reuse different bytes.

## Launch and offline policy

Snapshot is the default update policy. Prelaunch channel checks require explicit subscription and trust.

Offline launch is an explicit setting permitting the last completed installation when a network update check fails. It cannot bypass a failed signature, known incompatible runtime, unresolved conflict or pending recovery.

The CLI opts into the check with `instance launch --check-updates`; `--allow-offline` requires that flag. Only the channel-fetch result can report transport unavailability.

Authentication, sequence publication, release acquisition and content activation are outside the fallback boundary. HTTP refusals, size limits, cancellation and invalid redirects remain errors.

The expected completed release is bound into launch preparation, preventing a concurrent replacement from changing the selected runtime's input after the prelaunch decision. A channel runtime change requires consumer runtime preparation before activation; a caller-selected program is not proof of compatibility.

Launch errors distinguish update availability, acquisition, publication and game process failures. Updating empack itself requires independent tool policy.

Revalidating a saved channel observation requires exact agreement with its retained sequence floor: pack, origin, channel, sequence, and signed payload identity. Current keys, signature validity, and engine compatibility are checked again.

An incoming offer may advance an older floor; a saved reader cannot silently advance, clear, or lower it. An inconsistent saved pair remains inspectable but cannot authorize selection or launch.

Explicit channel observation authenticates and publishes a replacement pair through the normal approval path. The [maintained contracts](../../spec/README.md) distinguish these admission rules from cryptographic and native execution evidence.

## Native layout and snapshot application

The selected instance directory contains `game/` for installed content and `.empack/instance.json` for ownership. Immutable release payloads are retained at `.empack/releases/<sha256>.json`.

Authoring documents and `pack/` are not created or consulted. The root-bound instance record identifies its pack, side, installed release, selected choices and prior completed releases.

Copying the record to a different native root does not authorize replacement there.

Snapshot application takes an explicit payload digest. The CLI form is `empack --workdir <instance> instance install <release.json> --sha256 <digest>`.

`--side client|server` selects the environment. Relative immutable assets resolve beneath the selected release directory through no-follow handles.

`--file KEY=PATH` associates a separately supplied file with its exact release identity; `--choice KEY=VALUE` selects a stable alternative. Applying a snapshot never subscribes to a channel or establishes publisher trust.

Preparation verifies supplied files and bundled assets without network access. It can reuse disposable cache entries only after checking the release's address, size and original assertions.

A missing optional asset leaves an acquisition obligation; an explicitly associated missing file, unsafe path or corrupt asset remains an error. Cache lookup never creates the store.

Approved execution may cache local, supplied and downloaded bytes for exact repair after restart; unavailable storage or cache-only capacity exhaustion does not block installation. Missing referenced files appear as exact acquisition obligations in the preview.

Execution requires a network grant before using their HTTPS alternatives. Downloads share the engine's transfer limits and resource admission; every selected file must match both its original assertions and the release's content address before any instance change is published.

A failed transfer or verification preserves the previous installation. A download URL never changes the selected file identity.

Provider acquisition refreshes only the declared project, version and file role. Refreshed locators must remain compatible with the release's original assertions; they cannot substitute a newer version.

Provider world members share one verified archive acquisition. Extraction checks each exact member address independently and retains seed ownership.

Approved execution may reuse and populate the disposable verified-content cache; cached bytes remain subject to the same assertions.

A new instance uses declared choice defaults. Updates retain choices by stable key.

A newly introduced choice or an unavailable prior alternative requires a decision; a changed publisher default does not overwrite a saved selection. `instance options` lists saved values and available alternatives without mutation.

`instance options --choice KEY=VALUE` changes choices within the completed release; it cannot select another release or create an uninstalled instance. Its preview, acquisition, conflict checks and publication use the same instance operation.

Repair retains the new choices. Projection rejects colliding paths before content staging, including case and Unicode aliases.

Preparation captures the prior record, retained descriptor, and the union of old and incoming selected paths. Unrelated game data is outside this read set.

Content staging checks selected addresses and original source assertions independently. Only actual changes enter the write set, while all captured observations remain publication preconditions.

Payload installation alone does not authorize game launch; consumer/runtime preparation and launch coordination must also complete.

`instance check` reuses the root-bound completed-record/descriptor capture and effective inventory selection without building a repair plan or execution grant. It checks managed content and attributes against the release's original assertions, or the saved accepted identity for local overrides.

Seed/world entries remain player-owned; their bytes, absence and concurrent edits do not invalidate managed-content verification. The checker validates layout controls, saved enrollment/observation and the semantic Prism runtime profile, admitting the same harmless launcher cache saves as preparation.

It revalidates managed inputs and refuses active/unconfirmed runtime evidence without clearing it or inferring retirement. It does not fetch a channel, select a replacement release, reacquire content or certify a launch.

Failed checks retain useful findings and their original typed error.

`instance inspect` reads the root-bound completed record and validates its retained release descriptor. It does not inspect unrelated game bytes or mutate state.

`instance repair` retains the exact installed release, side and choices; `instance rollback <release-id>` accepts only a retained completed release. Both accept `--assets <directory>` and `--file KEY=PATH` for exact reacquisition.

Rollback can supply `--choice KEY=VALUE` when an older alternative needs a decision. Neither command advances a channel or reduces a subscription's sequence floor.

Repair rejects a different release or changed choices even through the library API. Rollback history authorizes selecting a descriptor, not overwriting changed managed files. The same three-way comparison applies to all three commands. Previewing maintenance captures and verifies inputs without replacing instance or game files.

## Caller-selected runtime execution

`instance launch -- PROGRAM ARGUMENTS...` runs a local runtime selected by the user or launcher. Program and arguments remain separate native arguments; release metadata cannot supply a program or shell source.

The executable is resolved before approval. Preparation verifies the completed record and its selected content; missing or modified managed bytes require repair or a conflict decision first.

The generic entry point coordinates execution of a caller-prepared runtime. With `--server`, PROGRAM is locally selected Java and empack prepends the completed release's typed JAR or argument-file entry point.

The descriptor cannot select a host executable. Trailing arguments remain separate native arguments.

The execution grant has a separate `run_runtime` permission. After approval, execution acquires an exclusive instance-run lock and a shared publication lock, then rechecks the captured observations.

The instance-run lock prevents a second managed process on that root; the shared lock prevents update, cleanup and publication recovery from changing that root while the process runs. Console streams are inherited without accumulating output or imposing the short timeout used for build tools.

Cancellation retires the owned process tree before releasing the lease. The receipt carries the real process exit status; a nonzero exit is a CLI failure.

After the immediate process exits, empack terminates remaining owned descendants and checks that the Unix process group or Windows job has no active processes. A kill request alone cannot clear runtime evidence.

Failure to establish retirement within the bounded cleanup period retains recovery evidence and blocks publication.

Managed launch commands retain the runtime status and return empack's classified status. An ordinary unsuccessful exit returns 1.

Runtime exit 130, Unix SIGINT and Windows console-interruption status are interruptions and return 130 after confirmed retirement and ownership cleanup. A runtime that handles an interrupt and exits 0 succeeds.

This policy applies only to completed instance runtimes, not build tools or Java probes. Cleanup failure, partial completion and required or uncertain recovery take precedence over cancellation and remain visible.

Standalone scripts that invoke Java directly return Java's status.

On Unix, an inherited console attached to the controlling terminal transfers foreground ownership to the runtime's separate process group before exec. Console input and terminal-generated Ctrl-C therefore reach the runtime; Ctrl-C can run its normal shutdown handler.

Empack restores its prior foreground group and terminal settings after retirement, including cancellation, runtime failure and spawn failure. Confirmed process retirement remains established if terminal cleanup fails: report that cleanup error and clear ordinary runtime ownership.

Failure to retire processes or clear persisted ownership still requires recovery.

The inherited console deliberately does not implement shell job suspension. Empack disables terminal suspend characters (Ctrl-Z and delayed suspend where available) before exec and restores them afterward; interrupt/quit behavior is preserved.

A runtime that deliberately changes terminal modes owns those changes while running. An externally stopped group remains owned, may be resumed with SIGCONT by the operator, and can still be terminated by cancellation.

A stop is never retirement. A background caller must first return to the foreground or redirect all console streams; empack does not steal another foreground group's terminal.

Fully redirected runtimes and captured build-tool processes do not acquire terminal ownership. Explicit operation cancellation retains the existing process-tree termination behavior; it is not a request for Minecraft's graceful `stop` command.

The host chooses the runtime and remains responsible for its compatibility and external resource use. Empack's acquisition grant does not sandbox the runtime's network or filesystem access. Independently started processes are outside this coordination.

Before starting a managed process, empack durably records runtime ownership in its host-private, root-bound publication state. Confirmed retirement removes that record.

A crash, panic or failure to establish retirement retains it, even when the operating system has released the locks. Further publication and launch refuse the unresolved record.

A missing parent process is not proof that Java or its descendants stopped.

After stopping all remaining runtime processes, the operator can use `instance recover-runtime --acknowledge-stopped`. This is an explicit assertion of retirement, not process detection or a command to kill a recorded PID.

Preparation captures the exact recovery record. Execution requires both exclusive locks and refuses a changed record or a live managed runtime.

Preview never clears evidence.

## Prism runtime transitions

Prism installations publish `mmc-pack.json` with the selected release and game content. The existing game and loader components must match the previously completed release.

Preparation updates those known components, preserves unrelated user components and attributes, and refuses duplicates, disabled required components or unexpected runtime drift. A new or runtime-changing profile belongs to the exact captured read set and recoverable publication.

When the existing profile already has the selected runtime, preparation and launch retain a read-only semantic observation instead: ordered components, exact versions, required flags, and unknown settings must remain unchanged, while serialization, replacement with equivalent bytes, and Prism-owned cachedName/cachedVersion/cachedRequires/cachedConflicts/cachedVolatile fields may change. These cache fields never authorize a different component selection.

Empack rechecks the profile before publication and runtime ownership without writing it back. Other instance files retain their normal exact native observations.

Managed rollback restores the selected runtime requirements while retaining unrelated components and played worlds.

Prism can save resolved dependency components after preparation begins. For a still-valid profile with the same locked game and loader, native instance installation/preparation and launch commands can discard the failed plan and prepare once more.

The fresh plan needs a new grant and retains the selected release, options, executable, arguments and publisher enrollment. A subscribed prelaunch update and its runtime wrapper share that single retry; they do not reselect or refetch the authenticated offer.

A retry reuses verified content and refuses if another download would be needed. The CLI reports this recovery on stderr.

It refuses repeated changes, invalid profiles, runtime changes or changed installation/update metadata. It never replays a publication, a started runtime or an uncertain/recovery outcome.

Cache-only saves do not need this retry.

A runtime-changing channel update stops the current prelaunch sequence. Apply `instance update --apply` while the launcher is stopped, then launch again so Prism reloads its component metadata and prepares the required game, loader and Java. Changing `mmc-pack.json` after Prism has loaded metadata does not update its in-memory launch plan. Empack does not download client game binaries or silently replace Java.

Generated reference distributions request an exact empack version through their bootstrap invocation. To distribute an engine fix, rebuild the pack with the new engine and publish the regenerated distribution. Installing a newer global empack does not change an existing export's requested version.

An approved authenticated channel observation remains saved when the runtime check refuses installation. Its anti-replay floor can advance while the completed game, profile and release stay unchanged. `--allow-offline` applies to the earlier channel connection failure; it does not authorize a runtime-changing authenticated release. Selecting server mode cannot turn a client installation into a managed server.

## Managed server runtime transitions

Server releases include verified runtime files and a typed `server_launch` entry point. Runtime JARs, libraries and generated loader arguments are required managed files.

Initial `user_jvm_args.txt` is a seed so local memory settings survive updates. The server adapter embeds the runtime bytes it already prepared; reference delivery continues to describe pack dependencies by their supported sources.

Embedding does not establish permission to redistribute third-party runtime binaries.

`instance launch --server -- JAVA ARGUMENTS...` chooses arguments from the completed release after checking its exact managed inventory. Server launchers use this entry point instead of retaining a version-specific JAR or argument-file path.

A subscribed prelaunch may update runtime and game files in one recoverable publication. A failed or interrupted update cannot start Java.

Rollback restores the previous managed runtime and entry point while preserving played worlds and JVM configuration.

The local operator selects Java. After runtime approval, `--server` runs a bounded version probe on that same executable under the instance lease.

The probe has a 15-second deadline and a 64 KiB limit per output stream. It requires a unique `java.specification.version` within the release's admitted Java majors and above its hard minimum.

Unknown compatibility admits only the explicitly preferred major. These checks follow the [shared Java policy](java.md); they do not establish gameplay compatibility.

A failed check retires the probe and blocks server execution. Unconfirmed process retirement preserves the runtime recovery marker.

Preview and declined approval never execute the probe.

A runtime update never installs or changes the empack executable or acknowledges the Minecraft EULA.
