# Maintain a modpack

A pack project is your editable source. Exported archives and installed game instances are separate copies. Start with the [first-pack walkthrough](../README.md#make-your-first-pack), then use this guide for later changes.

## Know which files to edit

| File or directory                        | Your change                                                                                               |
| ---------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| `empack.yml`                             | Mods, Minecraft and loader requirements, pins, and named exports                                          |
| `empack.lock`                            | Exact selections recorded by Empack; keep it with the project instead of editing resolved records by hand |
| `pack/`                                  | Configuration and other files included in the pack                                                        |
| `overrides/client/`, `overrides/server/` | Files for one side                                                                                        |
| `templates/`                             | Files rendered during a build                                                                             |
| `empack.bindings.yml`                    | Non-default destinations, companion-file roles, or installation policy                                    |
| `dist/`                                  | Generated archives to share                                                                               |

Use `empack --workdir my-pack …` from the directory containing your project, or run commands from inside `my-pack`. Relative input files resolve from the directory where you invoke Empack. Commit the authoring files and configuration sources; exporting does not update an existing game instance.

## Import an existing pack

For a Modrinth archive or CurseForge manifest ZIP you already downloaded:

```sh
empack init imported-pack --from ./pack.mrpack
```

Replace `./pack.mrpack` with your actual archive path. The command shows the destination and changes before approval. Keep your original archive until you have checked the imported files and built the required outputs. Missing restricted downloads are handled through [pending inputs](usage.md#shared-pending-inputs).

`init --force` and `init --from ARCHIVE --force` prepare a replacement before changing an existing project. Add `--dry-run` to inspect the affected files first; an invalid candidate or a declined plan leaves the existing project unchanged.

An approved replacement can remove files under `pack/` and `overrides/`. It preserves custom templates, prior `dist/` artifacts, and unrelated root files or directories.

A world inside a replaced source directory is part of that authoring input. Use [installed-instance updates](instances.md) for a game instance whose player data must remain separate.

## Choose the operation for your change

| Command                 | Meaning                                                               |
| ----------------------- | --------------------------------------------------------------------- |
| `init`                  | Create a project or import a supported archive                        |
| `add`                   | Add a dependency with its source and selection policy                 |
| `check`                 | Check the project, recorded dependencies, and applicable local files  |
| `manifest explain/diff` | Explain manifest settings or compare them with the lock               |
| `pin` / `unpin`         | Keep the current provider version, or allow a future change           |
| `remove`                | Remove dependency files, or use `--forget` to keep the files          |
| `sync`                  | Apply manifest changes while keeping valid locked versions            |
| `update`                | Check selected dependencies and preview or apply eligible updates     |
| `migrate`               | Preview or apply a Minecraft or loader change                         |
| `adopt`                 | Record intentional changes to tracked content without replacing files |

Use exact dependency keys from `empack.yml` or `empack.lock` when selecting existing dependencies. `add` and `adopt --from` accept source names, provider URLs/IDs and paths to identify new content. Removal does not infer a key from a display title or provider string. Known dependents and file ownership still constrain what can be removed.

Removing a dependency from the manifest does not delete its locked files: `sync` retains them, and they still ship in builds. Sync names retained selections that lack a recorded required path from the current manifest. Use `empack remove KEY` to request content removal; known requirements, incomplete dependency evidence, and edited-file safeguards still apply. `remove --forget` deliberately keeps the locked files.

Imported provider versions are recorded exactly in the lock without creating author pins. Ordinary `sync` keeps those selections; `update` can propose newer permitted versions, and `--apply` is required to apply them. Existing explicit author pins remain holds.

Choose the command from what you edited, not the file extension:

| Change                                                                           | Action                                                                                                                                |
| -------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| Dependency declarations, runtime settings or bindings                            | `sync` reconciles authored intent while retaining valid exact selections; use `migrate` to propose a runtime change before editing it |
| Ordinary authored files in source trees, outside tracked dependency destinations | Build captures their current bytes; no adoption is needed for each edit                                                               |
| A declared local dependency's source, separate from its destination              | `update KEY` previews refreshing its content; add `--apply` to install it                                                             |
| A tracked destination edited directly, including imported local configuration    | `adopt KEY` verifies and records the deliberate existing change without installing replacement bytes                                  |

Imported overrides are recorded as local dependencies with accepted content in the lock. When a source is also its destination, `sync` and `update` protect the recorded bytes rather than accepting edits automatically.

Use `adopt KEY...` to preview and accept eligible changes together. For a separate local source, the existing destination must also match that source; adoption cannot authenticate a modified provider file as the publisher's original.

Select exact keys from `empack.yml`, then review the prior and proposed content and requirements before approval. Adoption does not require changing the pack version.

See [project identity and initialization](manifest.md#project-identity-and-initialization) when creating or renaming a project.

## Sources, files, and credentials

Modrinth public resolution needs no API key. CurseForge requests use the bundled client key. A nonempty `EMPACK_KEY_CURSEFORGE` overrides it; keep private overrides out of the manifest and version control. Resolution and referenced downloads require network access.

Edit `empack.yml` directly or use authoring commands. Common provider mods can use `label: modrinth:SELECTOR`; use a mapping for side, content kind, or selection policy.

Put non-default file roles and destinations in optional `empack.bindings.yml`. Commit the manifest, lock, and bindings together so collaborators use the same declarations and exact selections.

A build requires the lock to satisfy the manifest; it does not update dependencies. Removing a manifest entry does not authorize deleting user files or required shared dependencies.

## Related dependencies and partial changes

Empack asks for a decision when a source or file role is ambiguous. An add or update batch applies no changes if any item fails under the default policy.

`--continue-independent` allows successful groups to be applied only when complete dependency information and file relationships establish their independence. Missing information keeps the requests together; it does not block a batch in which every request succeeds.

Failed groups keep their previous state. The result identifies any groups that were applied.

## Share the result

Use [distribution choices](distributions.md) to select an archive, then give recipients that output from `dist/`. Use [checks and updates](updates.md) for mod upgrades and runtime changes. [Manifest reference](manifest.md) owns exact source syntax and [troubleshooting](troubleshooting.md) covers retained dependencies, unavailable downloads, and interrupted work.
