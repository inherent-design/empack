# Develop Empack

This guide is for changing the CLI or library. To make a modpack with a packaged release, use the [first-pack walkthrough](../README.md#make-your-first-pack).

## Set up and build

`rust-toolchain.toml` selects the compiler, rustfmt and Clippy for local builds and all CI jobs. CI reads this file through the shared toolchain action; it does not install a separate floating stable compiler. Update the pin and test the dependency graph together. Coverage additionally uses `llvm-tools-preview` and cargo-llvm-cov.

Install Rust with rustup, and install mise and Python 3.11 or later. Running Cargo in this checkout selects the pinned Rust toolchain. cargo-nextest is needed for the test runner; it is not needed for a first CLI build. Strict live tests additionally require Java, provider access and any documented credentials. Never commit credentials or include them in diagnostics.

Native empack embeds the Java bootstrap used by managed exports. Run `mise run build:bootstrap` once before direct Cargo commands; normal mise build tasks include it.

The Java project's `bootstrap/mise.toml` pins its maintained build JDK and Maven, while the compiler targets Java 8. Rebuild after changing bootstrap sources or stamping a release version. `python3 scripts/build-bootstrap.py --check` checks an existing artifact without acquiring dependencies.

Pack authors using the packaged executable do not need these build tools.

For a first local build:

```sh
mise run build:bin
./target/debug/empack --help
```

The build task prepares the bootstrap and compiles the CLI. `--help` should list Author, Install, Publish, and Tools without loading a pack. Choose [tests for the affected behavior](testing.md#change-selection-and-final-gate) after making a change; live provider and full release suites are separate tasks.

Dependency and tool changes follow [Dependency maintenance](dependencies.md).

## Read the library API

```sh
cargo doc --no-deps -p empack-lib --open
```

The crate overview distinguishes typed engine requests from the existing CLI adapter. Follow the [request and lifecycle contract](design/api.md) when embedding the engine; a prepared action is not permission to execute it. The crate example hosts the existing command-line interface. An integration with its own interface uses typed engine requests and the approved execution path.

## Keep responsibilities in their existing owners

`empack-core` contains pure values and planners with no runtime or I/O dependency. `empack-lib` composes narrow ports, adapters and the operation engine. `empack` owns the host runtime and executable lifecycle. CLI translation and presentation live in the library application adapter. `empack-tests` exercises native executable workflows; library suites verify provider, archive, filesystem and process contracts.

The library's `testing` module is available to its unit tests and callers that explicitly enable `test-utils`. Keep fixture helpers inside that boundary. `empack-tests` opts in; ordinary CLI builds must not enable it. Check the ordinary package separately from the workspace test graph, whose features can be unified.

Do not introduce a broad session facade into the core, success-returning placeholder verifiers, deserializable approval proofs, or a second command-specific publication path. New features must contribute normalized intent, expected effects and verified postconditions. The [feature requirements](design/features.md) describe the useful capabilities the implementation must provide.

## Present useful results

Follow [Writing and information ownership](writing.md) for reader-facing summaries, technical disclosure, and safe next actions. The application adapter owns their rendering.

Organize root help as Author, Install and Publish, followed by shared Tools. Group the parser's existing command descriptions and preserve nested routes, aliases and terminal wrapping. A new root command needs an explicit group; help tests must still account for every visible parser command. Keep command meanings and effect rules in their existing owners instead of creating task-specific aliases.

Keep facts in their engine or report owner and human rendering in the application adapter. Exact identities, optional display metadata, and selection eligibility are separate facts; a better label must not change selection or require another provider scan.

Use `crate::terminal::json_text` for display-adapter JSON. It preserves decoded values while escaping terminal controls with valid JSON syntax; canonical and signed document writers remain separate.

Use `application::diagnostics` for completed failures. Owners provide readable `Display` context while typed stages, recovery facts, codes, and serialization remain stable.

Retain the full error chain: Anyhow context values are not always visible through standard error-source downcasts. Derive safe next actions from typed causes rather than matching text.

Progress belongs on stderr and must finish before the final report. Keep redirected progress current and bounded, JSON stdout parseable, Unicode names readable, and plain output usable without color.

Cancellation must preserve completed effects and cleanup failures. Review actual output with representative data, narrow terminals, and redirected streams as well as focused assertions.

## Maintain source and documentation

Run formatting and Clippy. Document exported contracts with inputs, outcomes and limitations. Prefer comments that explain an invariant over comments that restate code. Use structured, redacted diagnostics and remove temporary debugging output.

Keep normative requirements in `docs/design/` and operational instructions in the user guides linked from `docs/README.md`. Update contracts with behavior changes; keep run-specific evidence in CI and PRs.

Keep implementation status in the active PR; do not add historical delivery ledgers. The [verification registry](../tests/verification/README.md) owns acceptance requirements and discovery bindings, independently of run results.

Design contracts describe the target and must not claim unimplemented commands are available in a released executable.

Give each procedure and contract one owner and link to it from related guides. Lead user guides with the workspace, action and resulting files; keep proof construction and wire details in design references.

Reconcile completed review findings into those owners, remove superseded command instructions and transient progress narration, and preserve versioned evidence that still supports an acceptance requirement. Proposed behavior stays separate from current instructions.

A documentation cleanup must not turn a deferred proposal into an implemented feature or imply migration support for unsupported state.

Use short, natural paragraphs and preserve the reader's context when moving between commands and implementation details. Follow the per-document rewrite, assessment, and revision loop in the writing guide.

CLI flags and code keep their literal spelling. The brand reference is `inherent.design/packages/docs/knowledge/process-notes/prose-and-communication-reference.md` in the shared workspace.

## Verify contracts and release products

Maintained [Bend/Lean specifications](../spec/README.md) define selected domain contracts. Change relevant contracts, authored fixtures, and actual Rust/public-caller regressions together. `python3 scripts/verify.py specifications` checks the models independently of product and native qualification; see the specification guide for pinned tool setup.

Provider contracts use bounded local HTTP fixtures; opt-in live suites verify current provider behavior. Keep source assertions and environment semantics in fixtures rather than recording credentials or maintaining unused response archives.

Release builds use the reviewed version and require successful Main verification for the exact source commit before expensive qualification. Tag runs can publish after all release gates pass; manual dispatch only qualifies the candidate.

Git-cliff generates GitHub release notes from commits. Release automation does not write historical changelogs into the source tree.

Contributions use the [Apache 2.0 license](../LICENSE).

## Check bootstrap and native integration changes

Run `python3 bootstrap/tests/test_bootstrap.py --java /path/to/java` against the packaged JAR. The same JAR is tested on the majors admitted by the [Java policy](design/java.md). These tests require Python, Rust for a small native fixture, OpenSSL and Java keytool; they never use a personal instance. See the [bootstrap contract](design/bootstrap.md) for the boundary and release inputs.

For a Unix test of the complete JAR/native/Java console path, use `bootstrap/tests/test_native_runtime.py --help`. It requires a prepared disposable Prism instance carrying `.empack-bootstrap-fixture`, an explicit engine and Java, and a fresh output directory.

Create that marker only in an instance reserved for testing. The smoke checks input, terminal Ctrl-C, cancellation of stopped work, classified statuses and terminal restoration using a synthetic Java console.

It does not launch Minecraft or establish Prism GUI acceptance.

```bash
mise run check
mise run clippy
mise run test
mise run smoke
mise run test:live
```

Use a development branch and submit a PR to `main`. Commit coherent, reviewable landings. Record exact commands, outcomes and tested revisions; coverage is supplemental evidence rather than a substitute for contract tests.

Dependency and tool changes follow [Dependency and tool maintenance](dependencies.md), including coupled features, owned patches, generated outputs, and qualification.
