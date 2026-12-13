# empack

[![Latest Release](https://img.shields.io/github/v/release/inherent-design/empack?style=flat)](https://github.com/inherent-design/empack/releases/latest) [![License](https://img.shields.io/github/license/inherent-design/empack?style=flat)](LICENSE)

[![Verification](https://img.shields.io/github/actions/workflow/status/inherent-design/empack/pr-ci.yml?branch=main&style=flat&label=verification)](https://github.com/inherent-design/empack/actions/workflows/pr-ci.yml) [![Release checks](https://img.shields.io/github/actions/workflow/status/inherent-design/empack/release.yml?style=flat&label=release%20checks)](https://github.com/inherent-design/empack/actions/workflows/release.yml)

Empack creates, exports, and updates Minecraft modpacks. Describe the mods and runtime in `empack.yml`, then build an archive for your launcher or server.

Empack records exact dependency and runtime selections in `empack.lock`. You can also publish signed pack updates for Empack-managed installations.

Use the documentation at your installed release tag, especially when opening an existing project. [Supported formats and older projects](docs/troubleshooting.md#older-author-projects) explains compatibility and recovery boundaries.

Have a pack to play? Import its `.mrpack` or launcher ZIP into your launcher, or follow the supplied [server instructions](docs/servers.md). The steps below are for making a pack. Managed Prism and server distributions include their own Empack preparation tool; players do not need a global CLI installation.

## Installation

Download the archive for your operating system and architecture from [GitHub Releases](https://github.com/inherent-design/empack/releases), extract it, and place `empack` or `empack.exe` in a directory on your `PATH`.

```sh
empack --version
empack --help
```

Choose the beta release explicitly; GitHub's “latest” link may point to a different release. Use the archive matching your operating system and processor, not a source-code download. Rust and Java build tools are not needed to install the CLI. Running Minecraft needs the Java version required by the pack; client launchers normally select it for you.

## Make your first pack

This example makes a Minecraft 1.21.1 Fabric pack with Sodium, then exports it as a Modrinth archive. You need network access and a compatible launcher, such as Prism, to play the result. Minecraft 1.21.1 uses Java 21. Run these commands from a directory where you want to keep your pack sources:

### Quickstart

```sh
empack init my-pack --modloader fabric --mc-version 1.21.1 --java 21 --author "Your name" --pack-version 1.0.0
empack --workdir my-pack add --platform modrinth sodium
empack --workdir my-pack build modrinth
```

Review the selected loader, mod, and file changes when prompted, then confirm. Empack creates `my-pack/empack.yml`, an exact `empack.lock`, and a `.mrpack` under `my-pack/dist/`.

Import that archive into your launcher and start the new instance. The launcher acquires the referenced files; exporting alone does not install or launch Minecraft.

To include your own configuration, put it under `my-pack/pack/`, for example `pack/config/example.toml`, then build again. After editing dependency or runtime declarations in `empack.yml`, run `empack --workdir my-pack sync` before building. Keep the manifest, lock, configuration sources, and any `empack.bindings.yml` in version control; `dist/` contains the files you distribute.

| If you see…                             | Next step                                                                                                                             |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| A required download is unavailable      | Follow the printed `pending show` and `pending resume` instructions with the exact requested file. Do not substitute different bytes. |
| Authored settings and the lock disagree | Run `empack --workdir my-pack manifest diff`, then `sync` after reviewing your edits.                                                 |
| An interrupted change needs recovery    | Keep the project and its operation records. Use the printed `recover inspect` command before retrying.                                |

An imported `.mrpack` is a snapshot. Rebuilding your sources does not update an already imported instance. Launcher updates also follow the launcher's file rules; do not assume they preserve settings just because your authoring project marks them as defaults. [Managed instances](docs/instances.md) explain the alternative when you need Empack's file ownership and update rules.

## Pack authoring and distribution

- [Maintain a pack](docs/authoring.md): import an existing archive, edit configuration, add or remove content, and understand the project files.
- [Check for updates](docs/updates.md): preview newer mods, keep pins, and deliberately change Minecraft or loader versions.
- [Choose an export](docs/distributions.md): build Prism, Modrinth, CurseForge, server, or native archives, with referenced or bundled content.
- [Run a server](docs/servers.md) or [manage an installation](docs/instances.md): prepare files, preserve local choices, and apply pack updates.
- [Publish signed updates](docs/publishing.md) or [use generated CI](docs/automation.md): separate building, hosting files, and offering an update.

The [documentation index](docs/README.md) also routes to command reference, troubleshooting, API contracts, and development. [Manifest reference](docs/manifest.md) covers exact source and configuration syntax.

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md). Empack is developed by inherent.design contributors and licensed under [Apache-2.0](LICENSE).
