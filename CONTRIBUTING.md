# Contribute to Empack

Empack has a CLI for pack authors and an engine library for integrations. To make a modpack, use the [first-pack walkthrough](README.md#make-your-first-pack); you do not need this repository's build tools.

## Development

1. Read [Development setup](docs/development.md#set-up-and-build) for the pinned Rust toolchain, mise, Python, and the embedded Java bootstrap.
2. Build the CLI with `mise run build:bin`, then try `target/debug/empack --help`.
3. Find the existing owner in the [architecture](docs/design/architecture.md), change the relevant implementation and contracts, and run the [checks for that change](docs/testing.md#change-selection-and-final-gate).
4. Run formatting, check the combined result, and review the diff. Describe the concrete problem, resulting behavior, actual checks, and remaining limits when submitting a PR to `main`.

Use task-owned projects and state for tests. Keep personal packs, worlds, credentials, and required recovery data out of fixtures and diagnostics. Reading a proposal or historical report does not activate its implementation.

## Documentation and interface copy

Follow [Writing and information ownership](docs/writing.md), completing each document’s rewrite, source/task assessment, and revision before the next. User guides should finish a task with complete inputs and an expected result. Keep exact API, authority, persistence, and failure contracts in their existing reference owners. Examples must match the actual CLI or exported API; a working link does not prove a working example.

Run `mise run format:markdown` to format Markdown, then `mise run check:docs` for the same formatting, local-link, anchor, and fence checks used by CI. Run affected help/parser/output checks when changing executable strings. Preserve machine fields, diagnostic codes, command spellings, and exit behavior.

Keep project intents, proposed work, audit findings, and cleanup markers in Moment. Preserve program, workflow, environment, and business assertions, useful automation, required human tasks, and release/recovery gates when consolidating prose; a cleanup marker does not waive them.

## Find the detailed procedure

Choose the reference for the boundary you are changing:

- Engine, host, or API: [development boundaries](docs/development.md#keep-responsibilities-in-their-existing-owners) and [design contracts](docs/design/README.md)
- Tests and verification tools: [testing](docs/testing.md) and the [verification registry](tests/verification/README.md)
- Domain rules and proof fixtures: [Bend and Lean specifications](spec/README.md)
- Dependencies, toolchains, and owned patches: [dependency maintenance](docs/dependencies.md)
- Products and release preparation: [release verification](docs/releasing.md)

Contributions use the [Apache 2.0 license](LICENSE).
