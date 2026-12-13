# Consumer and human acceptance records

The candidate gate accepts operator-recorded tasks separately from native suites and the headless Prism parser probe. Here, manual acceptance means consumer observations outside the fixed CI suites; it may be automated. Reading a record does not run the task or independently establish that its description is true. The records retain observations from actual consumer workflows, bind them to the candidate and make the selected release requirements enforceable.

## Running consumer checks

A human contributor or authorized automation can perform these checks. Choose the procedure and release scope first, prepare disposable resources, and use the candidate archives named by the gate. The record format and required observations are the same for both operators; automation does not require a separate checklist or a transcript of its reasoning.

1. Record the candidate, consumer, runtime, and environment identities. Follow the selected procedure and retain the observations and supporting files it requires.
2. Record failures and incomplete steps honestly. Use the actual operator identity and permitted role. A maintainer-operated or automated task cannot stand in for a separately required fresh-user study.
3. Review the observations and submit the record through [candidate admission](#candidate-admission). Do not ask another person to repeat a completed check merely to endorse its operator.
4. After owned processes stop, remove disposable instances and scratch that the task created, retaining useful results and required recovery inputs.

Preserve existing profiles, accounts, active games, worlds, and player data. A procedure that needs an existing host profile does not authorize changing its other instances. Use only the applications, accounts, desktop access, and disposable resources authorized for the task. If sign-in, EULA consent, access, or a required environment is unavailable, name the missing prerequisite and continue independent checks. A blocked or unperformed observation stays blocked or unrun.

## Release scope

The [release scope registry](../tests/verification/requirements.json) owns the required procedures, host/product variants and approved deferrals for each release. Coverage exceptions apply only to their registered versions; operator guidance applies across releases. Keep every required automated gate and consumer variant. A supplied failed observation still blocks qualification, and an unrun observation remains `NOT_RUN` even when it is outside the selected release scope.

A registered scope selecting managed Prism reference and managed server console/GUI on macOS requires six checks: three workflows for both default and telemetry products. Review affected workflows when implementation, consumer dependencies or packaging change; a reduction of required coverage must be an explicit scope decision rather than a workaround for missing evidence.

The v0.8.8 scope selects managed and standalone bundled server console/GUI workflows on macOS for both products: eight checks. Include a Forge/NeoForge argument-file runtime with an authored JVM seed, verify the effective settings and preserve an operator edit through preparation and update or repair. All automated platform gates remain required.

The maintainer-approved v0.8.9 scope selects all eight launcher/import/server procedures on macOS for both default and telemetry products: 16 checks. These are Prism reference, Prism bundled, Modrinth import, CurseForge import, managed and bundled server consoles, and managed and bundled server GUIs. Linux/Windows manual variants, the Windows browser handoff, and the four separate human tasks are deferred for this version. Every automated native, archive, platform, specification, and tooling gate remains mandatory. Missing selected observations block qualification, supplied failures remain failures, and this approval does not apply to later versions.

On December 7, 2026, the maintainer separately approved the same 16 Mac consumer checks for v0.8.10. The same manual deferrals and mandatory automated gates apply only to this version. Each selected observation must bind the actual v0.8.10 candidate; v0.8.9 records do not supply those observations. Missing records block qualification, supplied failures remain failures, and unrun observations remain `NOT_RUN`.

On December 12, 2026, the maintainer selected CI/CD acceptance for this Windows bootstrap hotfix (v0.8.10-beta.6) and deferred all manual checks, including the 16 Mac procedures, Windows/Linux manual variants, browser handoff, and separate human tasks. Every automated gate remains mandatory. Windows bootstrap smoke checks must execute the actual command parsing and Java/native process boundary, including Microsoft Java 21.0.3. Deferred cases remain `NOT_RUN` with explicit release deferral; they do not become consumer or game passes. Supplied failures still block qualification. This approval covers only the successive candidates for this hotfix: v0.8.10-beta.1, v0.8.10-beta.2, v0.8.10-beta.3, v0.8.10-beta.4, and v0.8.10-beta.5 (unpublished), and the corrected v0.8.10-beta.6. The beta.3 candidate refreshes the pinned exact Java policy for Minecraft 26.4 after the beta.2 live catalog check found missing coverage; all automated gates are required again. The beta.4 candidate restricts archive-harness compilation to the unchanged declared CLI test targets and bounds compiler concurrency after repeated ARM runner shutdowns and an Intel Mac job deadline. This does not remove tests or relax their deadlines, assertions, native execution, or required evidence. The beta.5 candidate aligns the reviewed workspace release target with the new tag after beta.4 was refused before build stamping; release admission remains unchanged. The beta.6 candidate retains the library test binaries required by CLI crash/recovery fixtures, after beta.5 exposed their omission. The Intel Mac archive job receives 60 minutes for observed cold compilation, execution, and final admission; individual test and suite deadlines, retries, and required evidence remain unchanged. Later releases retain their ordinary acceptance scope.

The internal checklist is [acceptance-procedures.json](../tests/verification/acceptance-procedures.json). It covers reference and bundled Prism imports, mrpack and CurseForge imports, managed and standalone server consoles and GUIs, authorized startup, pending-work recovery, documentation tasks and sandbox publication. These are verification procedures, not additional product commands or a general workflow language.

When required by the selected release scope, Prism, platform-import and server consumer records cover Linux, macOS, and Windows for default and telemetry products. The registered-browser handoff procedure is Windows-specific. The selected host for human tasks is macOS. A result on one host does not supply evidence for another. Actual-consumer and human tasks remain unperformed until their records exist; helper tests cannot supply them.

The qualification profile selects the following existing workflows. Complete case definitions identify the required observations; they do not certify arbitrary custom configurations, every possible recipe or gameplay.

| Procedure                                              | Selected workflow                                                                                                                                        |
| ------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Prism reference                                        | Default reference snapshot import/preparation/startup, then a separately enrolled subscribed fixture for a signed runtime update and relaunch.           |
| Prism bundled                                          | Standalone bundled snapshot; recipient empack is unavailable.                                                                                            |
| Modrinth / CurseForge import                           | Platform snapshot imported through the supported consumer, with independent content/runtime verification and recipient empack unavailable during launch. |
| Managed server console / GUI                           | Generated reference-snapshot entry points, preparation before Java and comparison with the independent inventory. Console and GUI tasks stay separate.   |
| Bundled server console / GUI                           | Standalone bundled snapshot with recipient empack unavailable; direct Java status and retirement are observed.                                           |
| Windows desktop handoff                                | The registered browser opens the permitted page; only verified content can complete the pending operation.                                               |
| Human startup / recovery / documentation / publication | The separately attributed tasks in the checklist, including authorized accounts and a disposable publication repository.                                 |

For platform imports, keep empack unavailable in the consumer's launch environment rather than relying on it being unused. For managed server consoles, compare the installed inventory before testing input and shutdown. Record the actual application, dependency and runtime versions; missing prerequisites remain blocked. These selected consumer tasks complement all required native, executable, package and parser cases.

## Prism runtime update

The reference-instance procedure's signed update must change a supported Minecraft or loader requirement as well as selected content. Capture the old and proposed runtime/profile identities and independent inventories. Retain an unrelated user component, launcher-written icon and played-world sentinel so preservation is observable. A content-only update cannot establish the runtime-transition case.

Import a fresh generated reference snapshot and launch it through its shipped bootstrap preparation and wrapper commands. On Windows, the managed bootstrap may first bind Prism's selected Java command and request one relaunch before preparation; the maintainer approved this behavior for this hotfix. On the next launch, preparation must complete and startup must reach the selected runtime. On Unix, the first click must reach that runtime. Repeat launch with the same Java selection must also work without rewriting the binding. Retain redacted before/after component profiles, the selected native/JAR identities and observed preparation/startup counts. A controlled profile-save fixture does not replace this consumer observation.

Use the default reference snapshot for the initial import, preparation and startup checks. For the runtime-update steps, prepare a separate reference fixture with `updates: empack` and complete its explicit local enrollment before initial preparation, following the [publishing procedure](publishing.md). Retain both distribution identities and their independent inventories. This exercises the snapshot default and the deliberately subscribed update workflow.

Keep Prism running with the subscribed fixture's old profile loaded when the signed update becomes available. Launch through its generated wrapper: `instance launch --check-updates` must refuse the runtime change before starting the game or replacing the completed release, game inventory or component profile. Record the refusal and compare those inputs afterward. An authenticated channel observation and its anti-replay floor may advance; that is distinct from activating the new release.

Then stop Prism, apply the same selected update with `instance update --apply`, and restart the launcher so it reloads the component metadata. Check the new runtime/profile and content together, preservation of the unrelated component, launcher-written icon and player data, and actual startup through the selected runtime. Retain both runtime identities, the before/after profiles, inventories and redacted launcher/process observations. If the consumer, runtime or authorized startup is unavailable, record the missing step as blocked rather than substituting a fixture. See [Prism runtime transitions](design/instances.md#prism-runtime-transitions).

## Server GUI tasks

The separate `acceptance::server::managed-gui` and `acceptance::server::bundled-gui` procedures qualify the existing GUI entry points. Run them on an authorized desktop with disposable server roots, a selected Minecraft runtime that supports its server window and a GUI-capable Java installation. Record the actual desktop environment, server/runtime versions and generated distribution. A missing desktop or unsupported runtime remains blocked; console observations and fake tools cannot establish GUI behavior.

Use the extracted candidate's unmodified `start_gui.sh` or `start_gui.bat` as described in [Server distributions](servers.md). For managed delivery, retain preparation-before-Java evidence and use the admitted empack executable. For standalone bundled delivery, keep recipient empack unavailable. Compare the installed inventory independently, confirm the actual server window opens and `nogui` is absent, issue a command through that window, then stop the server through its GUI. Record process retirement, the resulting status and whether the invoking terminal remains usable. Use a disposable world; observe the existing EULA procedure without having empack accept it automatically.

Retain the relevant terminal log and GUI observations, such as a redacted screenshot and the server's response to the command. The GUI records are separate from the console records, which still exercise terminal input, interruption and shutdown. Both procedures require their declared Linux/macOS/Windows and default/telemetry variants. Writing these checklists or admitting synthetic records does not perform them.

## Windows registered-browser handoff

Run `acceptance::desktop::windows-download-handoff` in an isolated Windows desktop using the exact candidate and the ordinary registered browser. Record the browser name/version, desktop and URL association. A fixture executable replacing the opener cannot supply this record.

Start with genuinely pending restricted content and independently retained provider identity, assertions and expected inventory. Use public `pending list` and `pending show` output to identify the operation and its file key. Resume with the documented `--open-downloads` and `--downloads-dir` assistance, following [pending-work usage](usage.md#shared-pending-inputs). Observe the exact permitted provider page in the browser. Before supplying bytes, confirm that the operation remains pending: accepting an open request does not establish a completed download or installation.

Attempt association with wrong bytes and retain the refusal without changing the pending operation, author data or player sentinels. Download the actual required content through the permitted page, rename it, and explicitly associate it with the public file key. Resume the same operation and compare the completed inventory independently. Retain redacted public diagnostics and browser/download observations. A provider restriction, unavailable desktop, failed download or incomplete operation stays blocked or failed; neither a checklist nor a synthetic admission result substitutes for this task. Both declared product variants require their own observations.

## Record identity

Store each record and its supporting files in a separate evidence directory outside the tracked source. Use schema `1` and kind `operator-acceptance`.

| Field                                               | Required value                                                                                                                                            |
| --------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `source_revision`, `version`                        | The exact candidate source and version.                                                                                                                   |
| `archive_evidence_sha256`                           | Digest of the archive gate's `archive-evidence.json`.                                                                                                     |
| `target`, `platform`, `features`, `artifact_sha256` | An admitted native target, its OS family, `default` or `telemetry`, and the executable actually used.                                                     |
| `procedure`, `procedures_sha256`                    | An exact checklist ID and the digest of the checklist file at that source.                                                                                |
| `started_at`, `completed_at`                        | Ordered ISO dates with explicit timezones.                                                                                                                |
| `operator`                                          | Nonempty `id` and the checklist's permitted `role`: `maintainer` or `fresh-user`.                                                                         |
| `environment`                                       | Actual `os_version`, `architecture`, `tool`, `tool_version` and `runtime`.                                                                                |
| `subject`                                           | The pack's `project_revision`, exported `distribution_sha256` and independently captured `expected_inventory_sha256`. Passing tasks require both digests. |
| `observations`                                      | Every checklist step, in order, with `step`, `status`, `observed` and `evidence`.                                                                         |
| `files`                                             | Supporting files, each with a relative `path`, `sha256` and integer `bytes`.                                                                              |
| `status`                                            | The aggregate observed status, preserving failure, blocked or unperformed steps.                                                                          |

The product identity comes from the already checked archive or auxiliary telemetry build. A record cannot choose an unrelated executable. The pack distribution and expected inventory identify what the operator inspected; they are reported subject identities, not an automated re-verification of a potentially large pack archive. Keep the independent inventory and relevant consumer observations in the evidence.

Use the actual supported consumer and dependency configuration. Record its versions and relevant settings rather than calling a fixture or parser probe a launcher run. For licensed startup, use an authorized account and disposable test instances. Record the reached checkpoint without storing account credentials or claiming gameplay certification. Sandbox publication must identify its disposable repository and scoped permissions; it must not use a production publishing target.

For pre-release sandbox publication, provision the admitted candidate executable in the disposable workflow instead of invoking the generated installer's published-tag lookup. Keep the generated helper and its build, staging, tag checks and publication steps unchanged. Retain the original workflow and the provisioning diff, and record the runner's executable digest alongside the initializing executable's identity when they use different hosts. This checks the candidate's generated build/publication path; availability of its future release-download endpoint remains unverified.

## Observations and supporting files

Each step uses `PASS`, `FAIL`, `BLOCKED` or `NOT_RUN`. Its `observed` text states what happened, including limitations. Passing and failing steps must reference at least one retained supporting file. Unperformed steps may have no files, but must remain `NOT_RUN`; writing down an expected result does not establish it.

Supporting paths are relative to the record directory. Absolute paths, traversal, noncanonical spellings, symbolic links and duplicate files are rejected. The reader checks each file's current length and digest. Records are limited to 1 MiB, with at most eight supporting files of at most 16 MiB each. Redact secrets before capturing and hashing logs; do not attach authentication tokens, private keys or account data.

All attempts remain evidence. A later passing record does not erase a failed one. Missing hosts, feature graphs, steps or actual task records stay unqualified.

## Candidate admission

Add each reviewed record to the existing candidate-gate command:

```sh
python3 scripts/qualify-release.py gate \
  --payload .git/candidate-payload \
  --archive-evidence-sha256 "$ARCHIVE_EVIDENCE_SHA256" \
  --revision "$RELEASE_REVISION" --version "${RELEASE_VERSION#v}" \
  --acceptance .git/acceptance/prism-reference/acceptance.json \
  --output .git/candidate.json
```

Retain the other required suite, parser, tooling, rustdoc and candidate-execution arguments when invoking the complete gate. Repeat `--acceptance` for each record. This command admits existing observations; it does not launch a consumer. Missing or mismatched supporting files fail admission, and an incomplete candidate remains blocked even when one operator record passes.

The JSON and Markdown output identify the operator-reported scope. No consumer or human pass is provided by the repository's synthetic admission fixtures.

## Hosted handoff and gate resumption

Use the candidate archives and auxiliary telemetry products retained by one release workflow run. Download its `checked-native-archives` artifact and obtain `archive_evidence_sha256` from the SHA-256 of its `archive-evidence.json`. The source revision, version, executable identities and distribution observations in the records must describe those exact inputs. A new build or workflow run requires checking those identities again; a successful manual-dispatch rehearsal does not qualify a later tag's rebuilt payload.

After performing and reviewing the selected procedures, stage their existing JSON records and supporting files:

```sh
python3 scripts/acceptance-assets.py stage \
  --revision "$RELEASE_REVISION" --version "${RELEASE_VERSION#v}" \
  --archive-evidence-sha256 "$ARCHIVE_EVIDENCE_SHA256" \
  --record .git/acceptance/prism-reference/acceptance.json \
  --output .git/acceptance-upload-1
```

Repeat `--record` for the other reviewed records and attempts. Staging preserves their bytes and checks supporting files and candidate coordinates; the gate still establishes the product, procedure and outcome bindings. The output directory must be new. Its `staging.json` lists the files to upload. Record asset names contain the archive-evidence digest and the record's own digest; supporting assets use their content digest. Different attempts have different names, and shared supporting bytes need only one asset.

The container is a temporary dedicated draft release named `acceptance-v<version>`. Create or reuse it as part of the authorized release task. It contains acceptance data and remains separate from the shipping release. Remove it after completing the release as described below. For example, using Bash:

```bash
EVIDENCE_TAG="acceptance-${RELEASE_VERSION}"
gh release create "$EVIDENCE_TAG" --draft --target "$RELEASE_REVISION" \
  --title "Acceptance evidence for $RELEASE_VERSION" \
  --notes "Reviewed operator records and supporting files for candidate qualification."
shopt -s nullglob
assets=(.git/acceptance-upload-1/acceptance-*.json .git/acceptance-upload-1/observation-*)
gh release upload "$EVIDENCE_TAG" "${assets[@]}" --clobber
```

Use the intended repository's checkout or pass `--repo owner/repository` to the GitHub CLI commands. Reuploading staged content under the same digest name replaces identical bytes; preserve differently named earlier attempts. Do not remove a failed record to obtain a passing candidate.

The qualification job reads this draft through `scripts/acceptance-assets.py collect`. It selects every record for the exact archive-evidence digest, checks content addresses and supporting bytes, reconstructs the original relative paths, and forwards each record through `--acceptance` to the existing gate. Collection does not execute a task or grant a product identity. Missing accessible records remain missing obligations; access errors, changed bytes or incomplete assets fail collection and prevent qualification. Retrieved files and `intake.json` are retained with the gate report.

Supporting files are downloaded as exact binary bytes directly to files. When GitHub CLI advertises its terminal-escape output guard, collection explicitly permits those bytes only for that file sink; metadata keeps the guard. Retained PTY controls and image bytes are never rendered as terminal output during collection.

GitHub limits draft-release listings to callers with repository push access. The trusted qualification job therefore has `contents: write` permission, while the collector issues only GET requests. Publication stays in the separate tag-only job; manual workflow dispatch does not publish. See [GitHub's release API permissions](https://docs.github.com/en/rest/releases/releases#list-releases).

When native, parser and candidate-execution phases have succeeded and the gate is blocked only by missing operator tasks, complete those tasks, upload the reviewed records and rerun the failed gate in the same workflow run. Its successful build artifacts are reused. Gate reports have attempt-specific artifact names, and publication consumes the artifact selected by the successful gate output, including when only publication is retried. Earlier blocked reports remain available. Actual failed observations still fail the candidate; collection and a gate retry cannot erase them. Hosted execution of this handoff remains a separate check from the repository's mocked GitHub and admission tests.

## Completed release cleanup

After publication succeeds, verify the public release and its files against the qualified candidate. Confirm that the completed qualification artifact retains the collected records, supporting files and intake manifest, and keep a bounded local copy. Then remove that release's dedicated `acceptance-v<version>` draft and its assets so completed acceptance handoffs do not accumulate in the repository's release list. This cleanup is part of completing the release task; it does not need a separate maintainer action.

Verify the exact evidence tag and require that it is still a draft before deletion. Preserve the shipping release, version tag, unrelated drafts and retained qualification observations, including failed attempts. Keep the handoff draft while qualification or publication is incomplete. If a later gate retry needs it, restore the original retained record/supporting bytes through the staging procedure before rerunning the gate.

```bash
EVIDENCE_TAG="acceptance-${RELEASE_VERSION}"
if test "$(gh release view "$EVIDENCE_TAG" --json isDraft --jq .isDraft)" = true; then
    gh release delete "$EVIDENCE_TAG" --yes
fi
```
