# Release verification

Release the reviewed source through [the release workflow](../.github/workflows/release.yml). Its tag run requires successful Main verification for the exact source commit, then builds the products, verifies the archives, qualifies the candidate, and publishes unchanged bytes after all release gates pass. A manual dispatch exercises qualification without publishing.

Use [Verification](testing.md) for local suites and CI selection, and [consumer acceptance](verification-acceptance.md) for actual application checks, the hosted evidence handoff and completed-release cleanup.

Start each new beta sequence at `vX.Y.Z-beta.1`, then increment the final number for subsequent candidates. Bare `-beta` and `-beta.0` names are rejected for new publication; historical archive identities remain readable.

## Consumer and release evidence

Inspect exported manifests and archives independently, then test the actual supported consumer. Prism ZIP imports, Modrinth and CurseForge format acceptance, server startup and native instance updates are separate gates. Do not assume a TAR/7z tree is importable wherever a ZIP is accepted.

Use the authorized host profile and disposable instances under [Running consumer checks](verification-acceptance.md#running-consumer-checks). Authenticate through the launcher when needed; never copy account files into fixtures or publish credentials. Check the imported runtime components and selected file bytes. Prism may use `minecraft/` for platform imports and `.minecraft/` for native instance archives.

For a referenced Prism export, launch the imported instance and verify both native preparation and the `Prism → empack → Java` process chain. Change the test release descriptor without updating its expected hash, then launch again: empack must fail preparation, Prism must propagate the nonzero result, and Java must not start.

Restore the descriptor afterward. Modrinth and CurseForge snapshot imports must launch without empack hooks.

Record the consumer version and distinguish successful import, game startup and gameplay; these are different assertions.

Native release acceptance includes A-to-B updates, choices, user-edited configuration, manual content, offline policy, trust failures, runtime changes and rollback. Crash tests terminate a real subprocess at durable boundaries and recover in a new process. Use a played-world sentinel to prove update/rollback confinement.

Curated large-pack workflows run through the production CLI and resource profile. Inspect inventory and selected bytes, not only artifact size or exit status. Compare repeated sync and rebuild behavior with unchanged version labels.

## Extracted archive checks

Native release archives contain the executable and the repository's `LICENSE`. The bootstrap JAR carries the same notice at `META-INF/empack/LICENSE`, separately from its dependency notices. Archive admission also accepts older executable-only releases; any included license must be a regular root `LICENSE` of at most 64 KiB.

Set `RELEASE_VERSION` to the reviewed version without the leading `v`, and `ARCHIVE` to its absolute archive path. Run the fixed offline CLI suite on the archive's native execution host:

```sh
python3 scripts/check-release-archive.py --archive "$ARCHIVE" --sha256 EXPECTED_ARCHIVE_SHA256 --version "$RELEASE_VERSION" --target aarch64-apple-darwin
```

The checker captures and hashes the archive before extraction, admits only the expected regular executable and optional license notice, checks Unix executable attributes, and extracts outside the checkout into a path containing spaces. It invokes the shared `cli` suite with the extracted executable's exact digest and version, without discovery or rebuilding the product.

Each public command still uses the harness's isolated home, state and cache. Missing native execution support is `BLOCKED`; cross compilation is not a substitute.

The test harness itself is compiled from the current test checkout.

`target/verification-packages/` retains one package record and the underlying suite receipt, compiler inventory, JUnit and bounded logs per attempt. Archive and executable digests are rechecked afterward.

A changed, failed or unexecuted archive cannot pass. The record distinguishes the test-source revision from the product's caller-supplied identity; it does not establish the product's build provenance by itself.

The release workflow joins this evidence to the corresponding build record. It executes each of the five archives on its native target, including ARM64 Linux; cross-compilation alone does not satisfy execution.

The gate rechecks source, version, profile, features, archive/executable digests and the underlying compiler inventory and JUnit results. Unix packaging excludes host filesystem metadata, including macOS AppleDouble entries.

Only those tested archives enter the publication payload. Publication verifies its checksums and the gate's evidence digest again, without rebuilding.

`workflow_dispatch` accepts the reviewed version and exercises this pipeline without publishing. Tag publication requires `source`, `archive-gate`, and `candidate-gate`; the source check is repeated immediately before publication.

The latter applies the [source-owned release scope](../tests/verification/README.md#package-context-and-candidate-qualification), retaining all automated obligations and making the 21 staged portable groups mandatory from v0.9. Incomplete case decomposition, absent required evidence boundaries and missing observations block qualification, even when every archive test passes.

Missing platform execution remains a failure, not a cross-build pass. A configured workflow is not proof that its five-host execution has succeeded.

Incomplete native/consumer case bindings and missing observations still block candidate qualification. The workflow defines five-target archive execution, three-host default/telemetry native and live attempts, and the supported Prism parser probe.

Those producers do not establish a qualified candidate merely by being configured: their required records and the remaining consumer/manual evidence must be supplied and admitted. No approved low-risk waiver policy is installed, and this gate accepts no waivers.

Critical or actual-consumer omissions cannot be excused by a caller-supplied result label.

### Source and product builds

Release builds run `scripts/prepare-release.py` in a clean disposable checkout. The requested version must match the reviewed workspace release target.

Stamping changes only the workspace version and its local package entries in `Cargo.lock`; external dependencies and their checksums remain unchanged. The input record retains the source commit/tree, original and stamped Cargo-file digests and toolchain digest.

Build metadata uses the source commit's date, and both Cargo and cross build with `--locked`. A new dependency or an ambiguous lockfile shape requires a source change, not implicit dependency resolution during publication.

`Cross.toml` forwards only the public `GIT_HASH` and `BUILD_DATE` stamping variables into the cross-build container.

The fixed `scripts/release-artifacts.py build` producer compiles only the ordinary product and retains Cargo's JSON compilation units, metadata, tool version and a replayable feature audit in `compile.json` and its evidence files. Compilation bundles also retain `build.stdout` and `metadata.stdout` after credential redaction.

Admission replays the narrow, pinned Rustup-banner handling for Cross and compares the result with the recorded compiler JSON; unknown launcher output is refused. Registry package IDs retain their crate/version fragment while URL credentials and query values remain redacted.

Native and cross builds use the same verifier. Complete Cargo metadata names every emitted dependency unit; an unknown unit is refused rather than retained anonymously.

The audit rejects Tokio's development clock feature in ordinary products as well as the test-support package/features. The internal audit uses `package` for dependency names, including non-workspace crates.

Historical records remain bound to their original source and verifier. Cross 0.2.5 runs metadata inside the selected build container, so package identities and output paths use the same namespace as its compiler records; admission never guesses host/container path substitutions.

PR cross-build checks retain these records as compilation evidence, with execution still required on the Linux ARM64 target. Reusing a compilation output directory is refused; choose a fresh attempt so an unsuccessful build cannot overwrite or inherit a previous successful record.

Archive recording requires that compilation bundle, matches it to the reviewed source/stamped inputs and exact executable, and copies its evidence without another build. Archive admission recomputes the compiled feature graph, including cached units, before accepting package execution.

A payload missing that binding is refused. The native runner, archive producer and telemetry producer share the retained-audit writer and reader.

Synthetic admission fixtures and small Cargo workspaces verify the tooling; they are not final-package acceptance.

Build artifacts retain `build.json` and the compilation bundle; execution artifacts retain the package and suite receipts. `scripts/release-artifacts.py gate` validates their complete five-target set and writes `archive-evidence.json` plus `SHA256SUMS` alongside the unchanged archives.

The evidence explicitly records that full candidate qualification remains separate. The workflow also uploads each compilation-attempt directory as `product-compilation-TARGET`, including bounded logs when compilation fails before an archive exists.

That diagnostic upload uses the attempt path directly, rather than an environment value assigned only after a successful build. A failed or incomplete bundle remains diagnostic evidence and cannot authorize packaging or publication.

Long runner operations emit fixed phase labels and write `<phase>.progress.json` in their attempt directory before entering the operation. Archive capture, native-image inspection and the CLI suite have separate markers; the suite also marks compiler discovery and execution.

Records use `entered`, `returned`, `raised` or `interrupted` and measured elapsed time. They contain no command arguments, environment, child output or exception details.

Diagnostic storage or console failure preserves the underlying command outcome.

A returned phase can still have a nonzero or timed-out command. An entry without a terminal marker establishes only that the call was entered; it does not establish process retirement or the cause of an outer job cancellation.

A hard job stop may also prevent artifact upload. These markers are best-effort diagnostics with `qualification: false`; receipt admission rejects them as execution evidence.

Complete source/product, inventory and outcome receipts remain required.

### Candidate evaluation

To evaluate an already checked payload without publishing:

```sh
python3 scripts/qualify-release.py gate --payload /path/to/checked-native-archives --consumer /path/to/prism.json --archive-evidence-sha256 EXPECTED_GATE_DIGEST --revision FULL_COMMIT_SHA --version "$RELEASE_VERSION" --output /path/to/candidate.json
```

Run from the exact clean candidate checkout. This rechecks the archive payload's identity and evaluates the source registry, then writes JSON and Markdown with explicit outstanding obligations. Supplemental `--receipt` inputs are rechecked against inventory/JUnit, the same source/version and the actual shipped binary for that target. Bare suite receipts cannot admit arbitrary feature builds.

### Telemetry product

For a required telemetry variant, run the fixed auxiliary producer from the clean candidate checkout:

```sh
python3 scripts/check-auxiliary-build.py --version "$RELEASE_VERSION" --output target/verification-auxiliary
```

It stamps a disposable source clone, builds only the ordinary `empack` package with `--features telemetry --release --locked`, and runs the shared CLI and telemetry suites against the retained executable. The build uses an isolated Cargo home, a separate target directory, the pinned native compiler and the candidate's build date.

The original source checkout and default archives remain unchanged. Add each emitted `build.json` to candidate evaluation with repeated `--auxiliary` options; keep its executable and `suite/` evidence alongside it.

Admission checks the prepared inputs, compiler, fixed command, actual compiled feature graph, executable bytes and independently replayed suite results. The same retained compilation bundle is required; a declared telemetry feature or a matching version string cannot replace it.

The upload selection includes `compile.json`, all three compiler-proof files and both captured stdout files; the admission tests stage those exact globs and recheck the downloaded bundle. These are trusted workflow producer records, not third-party signed attestations.

Auxiliary builds can satisfy their explicit feature/host cases, but never package cases or replace any of the five shipped archives. Failures remain failures even if a later attempt passes. The candidate workflow produces telemetry evidence on Linux, macOS and Windows; it does not treat cross-compilation as native execution.

### Native and live execution

After archive admission, run the fixed native/live producer once on each of the three primary native hosts:

```sh
python3 scripts/check-candidate-execution.py --payload /path/to/checked-native-archives --archive-evidence-sha256 EXPECTED_GATE_DIGEST --auxiliary /path/to/telemetry/build.json --revision FULL_COMMIT_SHA --version "$RELEASE_VERSION" --output target/verification-candidate
```

It captures and extracts that host's admitted default archive outside the checkout and reuses the retained telemetry executable. It does not rebuild either product.

Telemetry bytes are captured into an owned temporary copy; Unix execution modes are established there because downloaded workflow artifacts need not retain them. The downloaded build proof and executable remain unchanged.

Four independent attempts cover native and live selections with default/minimal and telemetry/all-feature test graphs. `candidate-native` excludes the ordinary CLI binaries already exercised by the archive and telemetry producers; ignored APFS remount tests run separately on macOS.

Discovery accepts only those declared binary exclusions and rejects unexplained omissions. The live phase selects the full runtime suite, including historical Java 8 loaders, plus the required catalogs, providers, pinned import, hosted publication, server and Unix desktop-assistance routes.

CI supplies Zulu 8 and Temurin 21 and records the actual Java observations.

A blocked live prerequisite does not stop the other attempts or erase their results. The final execution status remains blocked or failed as observed.

Add each emitted `execution.json` with repeated `--execution` options, retaining its neighboring feature/phase directories. Admission replays every receipt, compiler, source, payload and binary identity; missing, duplicate or altered attempts cannot select a passing winner.

These supplemental observations do not confer package or actual-consumer proof. The candidate gate collects all three host records and still reports blocked or failed execution when the corresponding job is unsuccessful.

### Parser and tooling evidence

Repeated `--consumer` inputs admit the fixed Prism parser producer for the same clean source. Admission checks the supported Qt/compiler environment, probe and fixture identities, and every recorded setting.

A claimed PASS with broken required commands is rejected; an accurately recorded failure remains failed. This evidence contributes only to explicitly bound parser cases, independently of product features.

It cannot qualify actual Prism import/startup or any missing native case. The release workflow runs the same parser action as PR CI and requires its record before candidate evaluation.

Repeated `--tooling` inputs admit the fixed Python producer for the same clean source. The candidate workflow runs it before evaluation and retains its discovery, lifecycle, log and receipt files.

It contributes only to explicitly bound tooling cases; it does not supply product-feature, archive or consumer proof. The command returns `0` only for full qualification, `2` for missing obligations and `1` for failed or rejected evidence.

### Package observations and publication

Package cases reference ordinary executable test IDs, but require additional proof from the archive gate. Running the same test through ordinary CLI CI does not satisfy its package case.

Each package variant identifies an exact target triple; Intel and ARM64 evidence cannot substitute for each other merely because they share an OS. The `UX-085` package case checks local content export and instance preparation on all five targets.

Its remaining cases cover header admission, observation capture and installed native inspectors. These complete the group's case definitions; acceptance still requires execution of every applicable variant.

Packaged identity, help and usage errors belong to `UX-001`; generated helper execution belongs to `UX-081`. Their package cases also require all five exact target triples.

Before the archive's CLI suite runs, the package producer reads a bounded native header and records architecture plus native linker/load reports. It uses GNU `readelf --dynamic --program-headers --version-info --wide` on Linux, Apple `otool -L -l` on macOS, and MSVC `dumpbin /HEADERS /DEPENDENTS` on Windows.

The record retains the executable digest and length, actual inspector path, digest and version, exact arguments, host and timestamp, and bounded report bytes with their digests. A missing inspector blocks this package check; failed inspection or changed inputs fail it.

No inspector invocation executes the analyzed binary.

The archive gate independently extracts the checked archive and reads its header again before admitting the observation. It accepts only the five shipping thin, little-endian 64-bit profiles.

Package and archive-gate records use schema 2; older records must be regenerated, not migrated. This establishes the recorded architecture and preserves dependency/load metadata; it is not a complete image validator or a claim of compatibility with untested OS versions.

Actual execution on each native target remains a separate obligation. The controlled Python fixtures contain inert ABI headers and fabricated reports.

The native inspector test reads a copy of the installed native compiler without executing the copy; neither fixture kind supplies evidence for an actual empack distribution.

Header rules follow the [Linux ELF definitions](https://github.com/torvalds/linux/blob/master/include/uapi/linux/elf.h), [Apple Mach-O definitions](https://github.com/apple-oss-distributions/xnu/blob/main/EXTERNAL_HEADERS/mach-o/loader.h) and [Microsoft PE format](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format).

The release job rechecks both the archive-evidence digest and the qualification digest from its prerequisite jobs, including source, version and payload association, before publishing unchanged bytes. Candidate diagnostics stay in a separate workflow artifact; they do not become extra distribution files. A blocked candidate cannot reach publication through a passing archive job.

## Coverage and release qualification

The [verification registry](../tests/verification/requirements.json) selects release-specific consumer variants and deferrals. Automated native, package, parser, tooling and fixed-candidate execution remain required. Variant-level `required_for_release` and case/group `release_status` evaluate the selected scope without overwriting actual observations: unrun checks remain `NOT_RUN`, and supplied failures remain failures. Exceptions apply only to their registered releases.

People or authorized automation perform required consumer checks under [Running consumer checks](verification-acceptance.md#running-consumer-checks), using the same procedures and recording actual results. Use the actual operator identity; a required fresh-user task cannot be replaced by a maintainer or automated check. The acceptance guide owns execution, cleanup and missing-prerequisite handling; its records complement the automated suites rather than replacing them.

The PR coverage job retains `verification-coverage` diagnostics after failure: runner logs, compiler inventory, phase markers and any generated `lcov.info`. Failed commands also print a tail of their already-redacted log, limited to 40 lines and 8,192 characters. A successful LCOV report does not erase a failed test run. These diagnostic uploads and line-coverage figures do not supply native or final-package qualification.

Measure production-source coverage separately from inline test bodies where tooling permits. Coverage supplements behavioral evidence and must use the candidate revision.

Do not combine unrelated historical runs into a same-head acceptance claim. Native platform, provider, runtime and consumer results identify their tested revision, tool versions and explicit exclusions.

Release publication follows successful acceptance of one immutable candidate and dependency graph.

Generated project automation is covered by `scripts/tests/test_project_automation.py` and the executable `smoke_generated_workflow` contract. The latter initializes a pack with spaces in its name, builds Modrinth and Prism profiles through the generated helper, rejects a mismatched tag and excludes stale output. Python tests verify download digests, staging names, checksum contents and draft publication ordering. Windows CI executes generated batch scripts with native `cmd.exe`; Java fixtures check argument selection and exit status without claiming Minecraft gameplay.

Server archive tests check both console and GUI launchers in ZIP, TAR and 7z outputs. Native shell and Windows command fixtures verify the default `nogui` argument, its absence from GUI launchers, argument boundaries, preparation ordering and exit codes. Live runtime probes exercise console launchers; they do not certify desktop GUI rendering.

`cli_server` uses a Cargo-built executable in the external test package to observe Java probe and runtime invocations. It checks explicit/PATH program selection, approval, minimum versions, malformed probe output, exact arguments and game cwd.

Failed probes and unsuccessful runtime exits must allow a later launch without stale runtime ownership. Player data, `eula=false`, completed installation records and input/tool bytes remain unchanged.

The fixture records its digest and is absent from the ordinary product package's dependency graph.

On Unix, a separate public launch checks non-UTF-8 arguments. Linux also uses a non-UTF-8 executable name; the macOS fixture uses a Unicode name because its volume rejects the invalid filename bytes with `EILSEQ` before invocation.

The observer records native bytes independently of its readable JSON strings, which are null when UTF-8 cannot represent the value. Program and working-directory observations must resolve to the selected filesystem locations; the executable filename and arguments retain their exact native bytes.

This permits the OS to report either `/var` or `/private/var` without normalizing arguments. Empty arguments, Unicode, newlines and shell syntax must arrive literally in the installed game directory.

A bare non-UTF-8 program name must refuse PATH lookup with guidance to use an absolute path. Refusal preserves the installation; successful retirement permits another public launch.

This checks native argument transport, not Java or packaged output.

A compiler-discovered private driver supplies the actual generated server scripts as component setup. The test executes those files unchanged through the selected product and local fixture, using Bash on Unix and `cmd.exe` on Windows.

Console/GUI arguments, `JAVA_HOME`/PATH selection, preparation-before-probe, failure refusal and managed versus direct-runtime exit status have separate assertions. These checks do not start a JVM or a graphical application; official loader help/EULA probes and actual interactive consumer acceptance remain separate obligations.

The setup driver's empty ordinary invocation is not counted as acceptance evidence.
