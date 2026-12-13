# Dependency and tool maintenance

Update dependencies as a reviewed change to existing behavior. Choose the dependency, affected boundary, and required checks before changing versions; stabilization does not require an unrelated upgrade sweep.

## Builds and runtime admission

Reproducible builds use the reviewed manifests, lockfile, compiler, and bootstrap inputs. Those pins describe what was built; they do not require every compatible runtime or optional integration to use an identical version.

Use a supported compatible family for runtime admission where the API contract allows it, including minor and patch updates when that family’s compatibility policy permits them. Optional integrations should fall back or disable coherently when unsupported, while keeping the user's saved preference and the useful failure cause.

Preserve required dependencies, security checks, and known API boundaries, especially for pre-stable versions. Keep failures after initialization or effects begin visible; they do not establish that fallback or retry is safe.

Empack's signed minimum-engine requirement already admits a version range. A managed distribution's exact bootstrap engine, verified file digests, and locked provider selections serve different trust and reproducibility purposes; do not loosen those identities to make them look like an admission range.

## Version and configuration owners

| Boundary                   | Owning inputs                                                                                                                                                                            | Review together                                                                                                                    |
| -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Rust packages              | [Workspace manifest](../Cargo.toml), crate manifests, and [lockfile](../Cargo.lock)                                                                                                      | Enabled features, transitive changes, native targets, and minimum compiler requirements                                            |
| Rust compiler              | [Toolchain](../rust-toolchain.toml) and [shared CI action](../.github/actions/rust-toolchain/action.yml)                                                                                 | Formatting, Clippy, native compiler setup, cross compilation, and coverage tooling                                                 |
| Developer tools            | [mise tasks](../mise.toml) and [Markdown configuration](../dprint.json)                                                                                                                  | Local command behavior, formatter/plugin versions, and generated-file changes                                                      |
| CI tools                   | [Verification workflow](../.github/workflows/pr-ci.yml), [release workflow](../.github/workflows/release.yml), and their shared actions                                                  | Python, Nextest, uv, cross, coverage, runners, and resolved action identities                                                      |
| Consumer interpretation    | [Prism action](../.github/actions/prism-parser/action.yml), [probe](../scripts/check-prism-config.py), and [shared fixtures](../crates/empack-lib/src/engine/build/client/fixtures.json) | Application source, supported Qt version, restricted grammar, and public build preparation                                         |
| Java and external services | Verification suite prerequisites and the [testing guide](testing.md)                                                                                                                     | Runtime families, Java versions, provider access, transport behavior, and actual consumer checks                                   |
| Java bootstrap             | [Maven project](../bootstrap/pom.xml), [build tools](../bootstrap/mise.toml), [builder](../scripts/build-bootstrap.py) and [workflow](../.github/workflows/bootstrap.yml)                | Java 8 API/bytecode, shaded dependencies and licenses, reproducibility, native control protocol and the same embedded/released JAR |

Read the actual manifests and workflow selections. Some references use tags, floating versions, or distribution packages; record the resolved tools used by a relevant run rather than assuming every input is pinned. Cargo metadata and `cargo tree` help inspect dependencies, but they do not replace the compiler-unit audit of an ordinary product build.

Fixed integration-only compilation must preserve package feature activation as well as test names. The server CLI selection includes `empack-lib` so the expanded graph still enables its optional dependencies.

The fixed CLI suite also selects its compiler-discovered library test image explicitly because crash/recovery setup uses it, even though that image’s unit tests are not part of the CLI selection. Full native suites retain workspace discovery.

After Cargo or Nextest changes, compare complete selected identities and ignored policy, the actual compiled binary/graph, and driver discovery; do not infer equivalence from matching test counts.

Untagged engine capabilities are declared in [engine/mod.rs](../crates/empack-lib/src/engine/mod.rs); the independent expected automation version is in [the black-box harness](../crates/empack-tests/src/harness/process.rs). When a new protocol capability advances that development version, update both deliberately and check generated workflows and bootstrap invocation records. Keep the oracle independent of the producer, and leave workspace version stamping to the release tooling.

Cargo's intermediate build layout is not a stable interface. Use compiler JSON messages and Nextest's inventory to locate compiled units; retain the ordinary product's executable and feature audit when changing the toolchain. CI action upgrades also need input and runner checks: `setup-uv` publishes complete version tags rather than major-only tags, and `setup-python` no longer accepts the removed `pip-install` input.

CI's Java majors are deliberate compatibility targets. Keep the historical bootstrap/runtime jobs on their named major; replacing them all with the newest JDK removes coverage. Renovate disables major changes for these workflow runtime selections. Build-JDK maintenance remains separate, and new runtime majors need matching fixture labels, prerequisites and qualification.

Check the resolved build JDK against the vendor's general-availability release, including its patch/build identity. Tool-manager version strings can encode a fourth Java version component in build metadata; the displayed version alone does not establish a different runtime major. Record `java -version`, retain Java 8 compilation/API checks, and compare unchanged packaged builds after a compiler update.

GitHub-hosted coordination, parser and live-probe jobs have separate image selections from the Blacksmith native product builders and execution hosts. Review their installed tools and supported Qt configuration independently. Updating a coordination image does not change the published Linux binary's build host or establish a new minimum operating-system version.

Formatter updates must preserve the selected tracked Markdown files, including in linked worktrees with Git exclusions. The current configuration uses a pinned WebAssembly plugin. Review trust and execution changes before introducing remote configuration or process plugins, then run the repository formatting and link checks with the selected formatter.

Forge/NeoForge installer updates must requalify the selected launcher argument files and `user_jvm_args.txt` fallback separately. That JVM file is an operator seed: server composition may use an explicitly seed-owned authored file or rendered template for its initial bytes, while libraries and launcher arguments remain verified runtime inputs.

Check the fallback and both author-input paths, release assertions, full/reference exports and native update/repair/rollback preservation. A successful installer run alone does not establish correct composition.

See [server JVM options](servers.md#jvm-options).

Fabric meta [`6baa73e`](https://github.com/FabricMC/fabric-meta/commit/6baa73ed4336fdd00173bd0ea62a1d483221e426) adds the paired `UnlockDiagnosticVMOptions` / disabled `UseBASE64Intrinsics` mitigation to profiles from 1.18-pre2 onward. The library-runtime adapter recognizes that exact declaration and carries a closed JVM option through runtime evidence, standalone scripts and managed release execution.

It still refuses unknown arguments. Metadata or JVM updates must requalify the parser's positive/refusal fixtures, release minimum-engine gate, both generated script families and actual Fabric startup.

The startup probe observes the effective JVM flag; historical profiles without the declaration retain their old launch. If upstream changes or retires the mitigation, review the new metadata contract deliberately and retain the meaning of existing authenticated releases.

Before candidate qualification, check the exact Cargo lockfile against current RustSec data with `cargo audit --json`, recording the database revision and affected dependency chains. Apply available compatible security patches and verify the resulting graph, including platform-specific dependency resolution.

Triage maintenance warnings separately from published vulnerability/unsoundness findings; record the upstream owner and removal condition for a retained warning. Review the actual bundled Java dependency coordinates, including shaded transitive libraries, rather than only the POM's direct declarations.

Advisory results describe the queried versions and database snapshot, not an exhaustive security guarantee.

Use `trivy fs --scanners vuln,misconfig,secret --skip-dirs .git --skip-dirs target --skip-dirs bootstrap/target --format json --output REPORT.json .` for source inputs. Scan the packaged bootstrap separately with `trivy rootfs --scanners vuln --format json --output REPORT.json JAR_DIRECTORY`, where `JAR_DIRECTORY` contains the exact retained JAR.

Trivy's [language coverage](https://trivy.dev/docs/latest/coverage/language/) enables JAR analysis for root-filesystem scans rather than source-filesystem scans. Require the report to identify the expected bundled Java packages; an empty result is not a successful package check.

Retain scanner/database versions, source revision and JAR digest, and distinguish vulnerability findings from secret/configuration scan coverage.

Build the source-bound bootstrap JAR before native compilation and use that same admitted JAR in embedded and separate artifacts. Bootstrap dependency updates must retain Java 8 compatibility in packaged base classes and APIs.

Build with the pinned modern JDK, compare two unchanged packaged builds, and execute the same JAR on the admitted JVM majors. Inspect Maven's resolved runtime dependencies and retained license notices.

Exercise HTTPS refusal, archive admission, cache recovery and native cancellation when their dependencies change. A successful modern-JVM run does not replace Java 8 execution.

Changes to cancellation protocol 1 require coordinated Java/native tests; the minimum supporting engine is v0.8.5-beta. [Bootstrap](design/bootstrap.md) owns engine selection and release-input binding.

## Update procedure

The root `LICENSE` is a bootstrap build input. After changing it, rebuild the JAR and its source identity before native compilation; both the Python admission check and the native build script reject stale inputs.

1. Identify the reason for the change, upstream release/source, affected behavior, and the checks that can detect a regression. Separate a dependency correction from a new product capability. Keep author projects, instances, and credentials outside experiments.
2. Inspect workspace and crate manifests, the lockfile, feature declarations, target-specific dependencies, and build/probe scripts. Review coupled libraries together, particularly the telemetry stack, archive codecs, and native filesystem/process adapters. Do not enable test utilities in the ordinary product graph to make tests compile.
3. Make the narrow manifest and lockfile change. For a selected Rust package, replace `PACKAGE` and `VERSION` in `cargo update -p PACKAGE --precise VERSION`; review transitive changes rather than accepting the whole lockfile diff blindly. Subsequent builds and checks use `--locked`. A compiler-only or tool-only update may not need a dependency change.
4. Update affected callers, fixtures, schemas, generated automation, consumer probes, and documentation. Keep one implementation and remove obsolete internal callers under the active compatibility policy. Do not silently change authored presets, ownership rules, or supported user workflows.
5. Run focused regressions plus the relevant shared checks from [Testing](testing.md). Use the shared [mise commands](../mise.toml) for local/CI parity. Include minimal and expanded test graphs and the ordinary default/telemetry products where affected. Test native behavior on the required hosts; cross compilation is compilation evidence. Live/provider prerequisites and manual consumer tasks remain explicit.
6. For consumer changes, qualify the pinned application source with dependencies that application supports. The headless parser probe and actual import/preparation/startup establish different boundaries. For compiler or archive changes, retain the audit of the actual compiled product and repeat affected package checks. Codec checks must cover truncated streams, checksum errors, portable attributes and complete inventory traversal; a decoder may return valid bytes before reporting a later integrity failure. The 7z verifier uses `EntryDecision::Continue` to drain and validate every entry; skipping a block or stopping iteration does not prove completeness. Its member/output budgets are separate from decoder allocation limits.
7. Review the final diff and record actual commands, versions, source/artifact identities, outcomes, and limitations in the PR or retained verification evidence. Complete required fixed-candidate qualification after the change. Do not reuse an old package pass for newly built bytes or describe skipped checks as passing.

Do not automatically retry a failed mutating scenario. Preserve the useful failure evidence, diagnose it, and reset a disposable fixture or explicitly exercise recovery before retrying. Follow existing desktop and access restrictions when choosing where checks run.

Provider JSON diagnostics use [`serde_path_to_error`](https://docs.rs/serde_path_to_error/0.1.20/serde_path_to_error/) in the shared provider decoder. Updates must retain field-path tracking, redaction of dynamic map keys and raw values, and rejection of trailing JSON. Run the provider parsing/assessment fixtures, including historical metadata versus eligible payload admission, alongside the normal Serde tests. The typed problem remains context on the original catalog error; changing the helper must not turn external evidence failures into transport outages or hide internal failures.

## Prism integration updates

Prism configuration parsing and component-profile persistence are separate boundaries. When updating the supported consumer/probe version, inspect both its configuration reader and its component resolver, deferred saves, serialization defaults and prelaunch/wrapper order. Refresh the corresponding build/profile fixtures and first-launch checks. Consumer probes use the pinned application's supported Qt environment; Qt remains test tooling rather than an empack runtime dependency.

The [profile-save recovery](design/instances.md#prism-runtime-transitions) is empack host policy; it does not patch Prism. Preserve the distinction between cached labels, valid component changes and a different locked runtime.

Verify one fresh plan, bounded refusal under repeated writes, unchanged selection/enrollment, cancellation and no duplicate runtime/publication. A consumer update must not silently broaden the accepted grammar or make arbitrary failures retryable.

Retire an accommodation only after affected supported-consumer checks establish that it is unnecessary.

## Owned patches and workarounds

Before an update, inspect Cargo overrides, Git dependencies, vendored code, patch files, local wrappers, and upstream-related source comments. Classify each finding: an upstream patch, an adapter policy, a test fixture, and a generated file have different owners. The Prism probe compiles pinned unmodified consumer source; empack's restricted configuration validator is product policy, not a patch to Prism.

When a maintained patch, fork, or temporary dependency workaround exists, keep one concise record here with its owning source, upstream revision/issue, reason, affected versions/features/targets, coupling or application order, regression check, and removal condition. Link to that record from related procedures instead of duplicating instructions. Record only actual exceptions; an empty patch ledger adds no maintenance value.

Recheck each affected exception during an update. Remove it only after the replacement passes the relevant regression and call paths are updated. A patch applying cleanly does not establish that it is still necessary or correct.

The test-only `expectrl` / `ptyprocess` graph retains `nix` 0.26 and its `pin-utils` dependency. [RUSTSEC-2026-0441](https://rustsec.org/advisories/RUSTSEC-2026-0441.html) marks `pin-utils` as unmaintained; it is not a vulnerability finding. Ordinary-product compiler audits reject inclusion of this test tooling. Recheck the upstream terminal libraries during maintenance and remove the old dependency when a supported replacement preserves the real PTY, interruption and terminal-restoration checks. Keep the warning visible rather than adding an advisory suppression or a local fork merely to erase it.
