# Command reference

Use `empack COMMAND --help` for the options supported by your installed executable. Start with the [documentation task index](README.md) if you are choosing a workflow.

## Select the directory

`--workdir` selects an author project, installed instance, or publisher directory. Relative file arguments resolve from the directory where you invoke Empack, not from `--workdir`.

```sh
empack --workdir ./my-pack status
empack --workdir ./my-pack check
```

`status` describes the selected workspace. `check` validates authoring and applicable content. Neither command installs updates. [Checks and updates](updates.md) explain which question each answers.

## Authoring

[Maintain a modpack](authoring.md).

## Check the current project

[Check current selections](updates.md#check-current-selections).

## Checking and changing versions

[Preview dependency and runtime changes](updates.md).

## Installed instances

[Manage an installed pack](instances.md) explains the ordinary installation and update workflows.

| Command                                          | Meaning                                                                                    |
| ------------------------------------------------ | ------------------------------------------------------------------------------------------ |
| `instance install`                               | Install or apply an explicitly selected local snapshot into an instance root               |
| `instance ensure`                                | Launcher hook: install initially, then repair the active release without reverting updates |
| `instance update`                                | Check the subscribed channel and preview its update; use `--apply` to install              |
| `pending resume ID --file KEY=PATH`              | Resume a retained exact release with verified manual inputs                                |
| `pending discard ID`                             | Explicitly discard a pending recipe without changing the installation                      |
| `instance repair`                                | Restore the recorded release without selecting newer dependencies                          |
| `instance options`                               | Inspect/change persistent optional choices                                                 |
| `instance rollback`                              | Return managed content to a retained completed release                                     |
| `instance launch -- PROGRAM ARGS...`             | Verify completed content and run a locally selected runtime under an instance lease        |
| `instance check`                                 | Verify managed files, accepted overrides and saved state without repair                    |
| `instance inspect`                               | Show the completed release, saved choices and retained rollback releases                   |
| `instance subscribe` / `trust`                   | Enroll a channel and manage explicitly trusted publisher keys                              |
| `instance check-updates`                         | Authenticate and save a channel observation without installing content                     |
| `instance recover-runtime --acknowledge-stopped` | Clear runtime recovery evidence after all related processes have stopped                   |

## Native release example

[Install a local snapshot or follow a signed channel](instances.md#install-a-local-snapshot).

## Distribution selection

[Choose a distribution](distributions.md) explains consumers, delivery, and update settings.

### Optional content and missing downloads

[Choose optional files and resume downloads](distributions.md#optional-content-and-missing-downloads) before exporting.

## Publisher hosting

[Publish signed releases](publishing.md).

## Generated GitHub workflows

[Build archives in GitHub Actions](automation.md).

## Workspace status

Run `empack --workdir ./pack status` before choosing an author, publisher or instance operation. Add `--json` for the versioned report used by library clients, or select `--context author`, `publisher` or `instance` when a directory contains more than one context.

Status shows the pack, runtime, and lock status, followed by problems and next commands. Missing, invalid, and out-of-date locks remain distinct; `--json` includes the exact lock-document hash.

Installed instances show their release and game directory. Status recognizes publisher storage and saved pending work but does not authenticate their contents or authorize resuming them.

Inspection reads bounded control records without network requests or writes. If publication was interrupted, use `recover inspect` before relying on live documents.

A successful status command means the inspection completed, not that its records are ready for a build or launch. In JSON schema 1, inspect `selected`, `contexts` and `findings`; `content_verified` is false. A valid author record can still have a missing, invalid or stale resolution lock. An ambiguous workspace has no automatic selection. `--context` chooses the context shown in the human report; JSON retains the other discovered contexts as well.

Status does not verify installed content, authenticate a channel or establish that Minecraft will launch. `update` previews author dependency changes and applies them with `--apply`; `instance update` previews a published pack release and applies it with `--apply`. Neither updates empack itself.

## Shared pending inputs

Use the selected workspace or intended import destination for all four workflows:

```sh
empack --workdir my-pack pending list
empack --workdir my-pack pending list --json
empack --workdir my-pack pending show OPERATION_ID
empack --workdir my-pack pending show OPERATION_ID --json
empack --workdir my-pack --dry-run pending resume OPERATION_ID --file EXACT_KEY=/path/to/file
empack --workdir my-pack pending resume OPERATION_ID --file EXACT_KEY=/path/to/file
empack --workdir my-pack pending resume OPERATION_ID --downloads-dir /path/to/Downloads --open-downloads
empack --workdir my-pack pending resume BUILD_OPERATION_ID --downloads-dir /path/to/Downloads --wait-downloads 60
empack --workdir imported-pack pending resume OPERATION_ID --file EXACT_KEY=/path/to/file --exclude-auxiliary --java 21
empack --workdir my-pack pending discard OPERATION_ID
```

`pending list` summarizes saved work; `pending show ID` lists the recorded files, names, sizes, and checksums. Add `--json` for complete facts, including recorded download addresses.

Changed or unreadable records stay visible with their diagnostic. An ID accepts a unique prefix and stays bound to the selected root and exact saved record.

List and show do not fetch content or change state. Resume verifies supplied bytes and asks for fresh approval; discard removes only the selected saved recipe after approval.

Preview never opens browsers or scans Downloads. The [pending-input contract](design/pending.md) explains exact keys, unknown metadata, and bounded assistance.

## Interaction and failures

Without an interactive terminal, mutating plans require `--yes`. Piping `y` or `n` does not grant approval; closed input also returns a usage error with the next step. Use `--dry-run` to inspect a plan without approval. A resumed operation needs fresh approval even if its earlier save used `--yes`.

Initialization, import and instance previews identify the selected directory before approval.

Preview may resolve remote facts and use temporary scratch, but writes no project, instance, durable cache, subscription, tool installation or recovery record. Declining approval has the same preservation requirement. Unattended confirmation cannot invent missing choices or bypass integrity and ownership checks.

`empack doctor` reports the binary platform and locates Java on `PATH` without executing it or loading an author project. `--details` adds native capabilities and available build information. A missing Java is informational unless you request a check.

`doctor --java /path/to/java` runs a bounded local version probe. Relative paths resolve from the invocation directory.

Add `--minecraft 1.21.1` to compare that major with Empack's recommendation and admitted majors for that exact game version. Without `--java`, this checks Java from `PATH`.

An unknown profile stays unverified and makes the requested check fail. Mods and loaders can impose stricter requirements; a version probe does not test startup.

`--json` preserves a failed report, and `--quiet` hides progress. Explicit probes cannot run with `--dry-run`.

Managed server launch separately checks its selected Java against the pack requirement after approval.

Manual inputs use exact obligation-to-path associations. Resume retains original assertions and rejects stale recipes. Browser opening and bounded download waiting are explicit options rather than side effects of confirmation.

Errors identify phase, affected object, expected/observed state, known effects and recovery action. Failure before publication differs from recovery required after possible effects. Completion is not reported until durable postconditions verify.

If publication was interrupted, inspect the selected root with the same state directory used by the interrupted command:

```sh
empack --workdir ./instance --state-dir ./state recover inspect
```

Recovery diagnostics print an inspection command with the selected workdir and state directory. Inspection lists the available actions and operation ID.

Copyable commands are quoted for the named shell: Bash/zsh on Unix or PowerShell on Windows. They require `empack` on `PATH`; inspect the plan before confirming it.

A path that cannot be represented safely gets a diagnostic asking you to use the original directory selections. Empack does not print a command that would select a different path.

`recover finish --operation ID` completes the verified candidate. For an interrupted publication that has not started restoring, `recover restore --operation ID` is an alternative that undoes its owned changes.

Creation and an already-started restoration support finishing only. Keep both directory selections on subsequent commands.

Recovery does not require valid author documents. External edits can require a decision; do not remove recovery records to force another install.

Runtime recovery is separate: stop all associated processes before `instance recover-runtime --acknowledge-stopped`.

`clean builds` removes generated distributions, while `clean cache` retires disposable cached content. `clean all` means builds and cache; it does not erase author sources, installed worlds or recovery evidence. Preview the selected cleanup with `--dry-run`.

`clean continuation`, `clean import`, and `clean sync` discard saved work for the selected project or import destination while keeping its input bytes. Stale saved work can be discarded without resuming its instructions.

`clean retained` removes disposable inputs only from categories with no saved records. It preserves unknown neighboring files and recovery evidence, and refuses while a save owns the storage.

Other saved operations can still need the same content category. These scopes are explicit; `clean all` does not select them.

Artifact cleanup respects active runtime and publication ownership. After an interrupted cleanup, use recovery finish or restore before another artifact cleanup.

`clean recovery` previews and removes eligible recovery copies from the selected existing project's settled operation. Preview with `empack clean recovery --dry-run`, then approve the displayed selection with `--yes`.

It keeps the committed journal, installed release assets, and current project and world files. Active recovery, unknown formats, changed identities, and shared or corrupt recovery copies refuse cleanup.

Complete interrupted recovery first. This command does not sweep unrelated or unreachable project records, and `clean all` does not select it.

Run build cleanup and recovery-copy cleanup separately because build cleanup creates a new publication journal.

Workdir and relative input paths resolve from the directory where empack was invoked. Relative `--state-dir` and `--cache-dir` paths use that same directory, independently of `--workdir`. A relative initialization destination is a child of the selected workdir. State holds durable operation and recovery records; cache content is disposable.

Configuration precedence, from lowest to highest, is defaults, `.env`, `.env.local`, inherited environment variables, then explicit CLI options. Dotenv files are read from the invocation directory; selecting `--workdir` does not load that project's dotenv files. Quote paths containing spaces in dotenv files and pass each CLI path as one argument. The corresponding environment variables are `EMPACK_WORKDIR`, `EMPACK_STATE_DIR` and `EMPACK_CACHE_DIR`.

Command results and requested JSON use stdout. Checking messages, provisional catalog/acquisition progress, warnings and errors use stderr. Progress reports observed records or bytes, not an estimated completion percentage, and does not change the final result. `update --quiet` hides its progress while retaining reports and errors.

Help and version display flags remain available when unrelated dotenv files are malformed. Ordinary commands, including `doctor` and an invocation with no command, load configuration and report malformed dotenv as an error. With valid configuration, invoking no command prints help guidance without creating project or host state.

## Reports, logs and exit status

Commands with `--json` reserve stdout for their report. Logs go to stderr for those commands even if `--log-output stdout` is configured. `--log-format` selects compact `text`, multiline `pretty` text or `json` log events, without changing the report schema; `--color always` does not add terminal escapes to JSON reports. Human-readable commands continue to honor the selected log destination.

Check the exit status as well as the report. A failed command can return useful partial results, such as `update --all --json`, with diagnostics on stderr.

Failure before a report is available does not produce a successful empty report. Cancellation preserves completed effects, cleanup failures, and recovery requirements.

Ctrl-C at a prompt cancels that decision; it does not approve it. A later resume or recovery still requires fresh confirmation.
