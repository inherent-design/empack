# Empack documentation

Start with the task you want to finish. Use the documentation from your installed release tag; the main branch can describe changes ahead of a published binary.

## Make and maintain a pack

The [first-pack walkthrough](../README.md#make-your-first-pack) covers installation, adding a mod, exporting, and opening the result. Continue with the guide for your next change:

- [Pack authoring](authoring.md): import a pack, edit its files, or add and remove content
- [Checks and updates](updates.md): check current files or preview newer versions
- [Distribution choices](distributions.md): select a launcher or server archive
- [Manifest reference](manifest.md): edit sources, pins, runtime settings, or build profiles
- [Project automation](automation.md): build archives in GitHub Actions
- [Publishing](publishing.md): offer signed updates from your own host

## Install and run a pack

Import a `.mrpack` or launcher ZIP through the intended launcher. For an extracted server, use [Running a server](servers.md). Use [Managed installations](instances.md) when you need Empack's own installation, update, repair, or rollback commands.

For a failed or interrupted task, start with [Troubleshooting](troubleshooting.md). [Command reference](usage.md) explains directory selection, inspection, pending downloads, recovery, cleanup, output, and exit status.

## Develop or integrate Empack

Begin with [Contributing](../CONTRIBUTING.md) and [Development setup](development.md). Library users can start with the [crate API overview](../crates/empack-lib/src/lib.rs); generated Rust API documentation owns callable signatures and examples.

- [Design contracts](design/README.md): planning, execution, and publication
- [Bend and Lean specifications](../spec/README.md): modeled invariants and their limits
- [Testing](testing.md): choosing checks for a change
- [Native verification](testing-native.md): process, terminal, and consumer boundaries
- [Release verification](releasing.md) and [consumer acceptance](verification-acceptance.md): qualifying and publishing exact products
- [Dependency maintenance](dependencies.md): reviewing dependency and tool updates
- [Writing and information ownership](writing.md): writing docs, help, and diagnostics
- [Modrinth](reference/MODRINTH.md) and [CurseForge](reference/CURSEFORGE.md): provider identities and downloads
