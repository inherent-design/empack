# Empack documentation

Start with the task you want to finish. Use the documentation from your installed release tag; the main branch can describe changes ahead of a published binary.

## Make and maintain a pack

The [first-pack walkthrough](../README.md#make-your-first-pack) covers installation, adding a mod, exporting, and opening the result. Continue with the guide for your next change:

| Task                                                     | Guide                                    |
| -------------------------------------------------------- | ---------------------------------------- |
| Import a pack, edit its files, or add and remove content | [Pack authoring](authoring.md)           |
| Check current files or preview newer versions            | [Checks and updates](updates.md)         |
| Select a launcher or server archive                      | [Distribution choices](distributions.md) |
| Edit sources, pins, runtime settings, or build profiles  | [Manifest reference](manifest.md)        |
| Build archives in GitHub Actions                         | [Project automation](automation.md)      |
| Offer signed updates from your own host                  | [Publishing](publishing.md)              |

## Install and run a pack

Import a `.mrpack` or launcher ZIP through the intended launcher. For an extracted server, use [Running a server](servers.md). Use [Managed installations](instances.md) when you need Empack's own installation, update, repair, or rollback commands.

For a failed or interrupted task, start with [Troubleshooting](troubleshooting.md). [Command reference](usage.md) explains directory selection, inspection, pending downloads, recovery, cleanup, output, and exit status.

## Develop or integrate Empack

Begin with [Contributing](../CONTRIBUTING.md) and [Development setup](development.md). Library users can start with the [crate API overview](../crates/empack-lib/src/lib.rs); generated Rust API documentation owns callable signatures and examples.

| Question                                                       | Owner                                                                                      |
| -------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| How is a command planned and applied?                          | [Design contracts](design/README.md)                                                       |
| Which invariants have executable models and proofs?            | [Bend and Lean specifications](../spec/README.md)                                          |
| Which checks should I run for a change?                        | [Testing](testing.md)                                                                      |
| How are native process and consumer boundaries checked?        | [Native verification](testing-native.md)                                                   |
| How is an exact release qualified and published?               | [Release verification](releasing.md) and [consumer acceptance](verification-acceptance.md) |
| How are dependencies and tools updated?                        | [Dependency maintenance](dependencies.md)                                                  |
| Which review material is useful, and what can be consolidated? | [Review scope and markers](review-scope.md)                                                |
| How should docs, help, and diagnostics be written?             | [Writing and information ownership](writing.md)                                            |
| How do provider identities and downloads differ?               | [Modrinth](reference/MODRINTH.md) and [CurseForge](reference/CURSEFORGE.md)                |

## Proposals and historical decisions

[v0.9 browser authoring](candidates/v0.9.0-beta-browser-authoring.md) is a proposal, not an available browser application. [v0.8.9 contract decisions](candidates/v0.8.9-contracts.md) retain the selected scope and its exclusions; current behavior is explained in the linked user guides and design contracts. Run-specific results belong to their tested source and artifacts.
