# Contribute to Empack

Empack has a CLI for pack authors and an engine library for integrations. To make a modpack, use the [first-pack walkthrough](README.md#make-your-first-pack); you do not need this repository's build tools.

## Development

1. Read [Development setup](docs/development.md#set-up-and-build) for the pinned Rust toolchain, mise, Python, and the embedded Java bootstrap.
2. Build the CLI with `mise run build:bin`, then try `target/debug/empack --help`.
3. Find the existing owner in the [architecture](docs/design/architecture.md), change the relevant implementation and contracts, and run the [checks for that change](docs/testing.md#change-selection-and-final-gate).
4. Run formatting and review the combined diff. Submit a focused PR to `main` with the problem, resulting behavior, actual checks, and remaining limits.

Use task-owned projects and state for tests. Keep personal packs, worlds, credentials, and required recovery data out of fixtures and diagnostics. Reading a proposal or historical report does not activate its implementation.

## Documentation and interface copy

Follow [Writing and information ownership](docs/writing.md). User guides should finish a task with complete inputs and an expected result. Keep exact API, authority, persistence, and failure contracts in their existing reference owners. Examples must match the actual CLI or exported API; a working link does not prove a working example.

Run `mise run format:markdown` to format Markdown, then `mise run check:docs` for the same formatting, local-link, anchor, and fence checks used by CI. Run affected help/parser/output checks when changing executable strings. Preserve machine fields, diagnostic codes, command spellings, and exit behavior.

The [review scope and markers](docs/review-scope.md) distinguish meaningful tests and automation from prose that can be consolidated. A purge marker does not authorize deleting a test or waiving a release requirement.

## Find the detailed procedure

| Change                                     | Reference                                                                                                                                  |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Engine, host, or library API               | [Development boundaries](docs/development.md#keep-responsibilities-in-their-existing-owners) and [design contracts](docs/design/README.md) |
| Tests or verification tools                | [Testing](docs/testing.md) and the [verification registry](tests/verification/README.md)                                                   |
| General domain rules or proof fixtures     | [Bend and Lean specifications](spec/README.md)                                                                                             |
| Dependencies, toolchains, or owned patches | [Dependency maintenance](docs/dependencies.md)                                                                                             |
| Product builds or releases                 | [Release verification](docs/releasing.md)                                                                                                  |

Contributions use the [Apache 2.0 license](LICENSE).
