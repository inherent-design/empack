# Choose a distribution

Build the archive your recipient can open. Run commands in the author project, after reconciling any manifest changes with `empack sync`.

| Recipient                                                 | Output                                                                            |
| --------------------------------------------------------- | --------------------------------------------------------------------------------- |
| Prism or another mrpack-compatible launcher               | `empack build modrinth`, then import the `.mrpack`                                |
| Prism with Empack preparation and optional signed updates | `empack build prism`, then import the ZIP                                         |
| A CurseForge-compatible launcher                          | `empack build curseforge`, then import the manifest ZIP                           |
| A dedicated server                                        | `empack build server`, then extract the complete archive and use its start script |
| A caller using Empack's installation commands             | `empack build empack`, then extract its native release and assets                 |

`empack build --explain` shows configured outputs and their effective settings before building. The commands use a unique matching configured profile; select `--profile NAME` when several profiles use the same consumer. The output path is shown by the build.

## Save build choices in profiles

Add named output profiles to the `build` section of your existing `empack.yml`. Each profile selects the recipient, delivery, environment, update behavior, and archive format.

`build.default` selects the profiles a plain `empack build` builds together. The example below supplies that section; add it to a complete manifest.

One author project and lock can produce several distributions at the same pack version. The distribution is what a recipient opens; its embedded release describes the exact content to install.

A profile saves build settings, while a channel offers signed releases for later updates. The pack version is a human label, the release ID identifies exact bytes, and the channel sequence orders signed offers.

Choose delivery and future-update behavior for each recipient:

| Profile choice         | Recipient behavior                                                                                                             |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `delivery: references` | Acquire exact referenced content during preparation; authored assets and required prepared runtime files can still be included |
| `delivery: bundled`    | Include pack content in the archive                                                                                            |
| `updates: snapshot`    | Prepare the selected fixed release without following a channel                                                                 |
| `updates: empack`      | Require explicit publisher enrollment and check its channel before launch                                                      |

Reference delivery alone does not enable automatic pack updates. Managed Prism and server exports include the [bootstrap](design/bootstrap.md); ordinary recipients use the launcher or start scripts without a global empack installation. Java and any required manual downloads remain recipient prerequisites.

```yaml
build:
  default: [launcher]
  profiles:
    launcher:
      target: prism
      delivery: references
      environment: client
      updates: snapshot
      format: zip
    dedicated:
      target: server
      delivery: references
      environment: server
      updates: snapshot
      format: tar.gz
```

```sh
empack build --explain
empack build --profile launcher --explain --json
empack build --profile launcher --profile dedicated --optional-defaults
empack build prism --delivery references
empack build --ad-hoc empack --environment server --delivery references
```

A consumer argument selects its unique configured profile. If several profiles use that consumer, select one by name.

`--ad-hoc` starts from built-in snapshot settings with reference delivery for every consumer. `--delivery`, `--environment`, `--updates`, and `--format` override selected settings without editing the manifest; Modrinth and CurseForge require ZIP.

Explanation shows the effective settings, their origins, recipient requirements, and known manual inputs. It does not check downloads or cache availability.

Invalid policies and colliding output paths fail before acquisition. Continuation retains the effective profiles and rejects policy overrides or changed author inputs.

An ordinary platform archive uses the launcher's import workflow. A managed Prism export includes preparation commands and can require explicit publisher enrollment for signed updates.

Server exports retain their exact runtime and startup requirements. Use their generated start scripts after extracting the complete archive.

### Optional content and missing downloads

Materialized outputs need explicit optional-file choices. `--yes` approves a complete plan; it does not choose optional content. Use authored defaults or name a choice:

```sh
empack build prism --optional-defaults
empack build server --optional 'CHOICE=true'
```

Use the choice key printed by the command. Prism, server and CurseForge outputs support these selections. Modrinth/native-only builds reject the switches; mixed builds retain their authored participation while applying choices to the other outputs. `build --explain` shows each output's effective policy.

Reference exports may require `--allow-optional-metadata-loss` when their format cannot retain choice keys, defaults or descriptions. This acknowledges the stated conversion; it does not permit lost required files.

If acquisition requires a manual download, the command reports and saves the missing obligations after approval. Use the saved operation ID and exact file key printed by `pending show ID`:

```sh
empack pending list
empack pending show OPERATION_ID
empack pending resume OPERATION_ID --file 'EXACT_KEY=/absolute/path/to/download.jar'
```

Missing import files are reported with their exact selector and a local-file argument when representable. After saving the import, its Downloads-folder search is also available. Continuation keeps the original recipes and verifies the supplied bytes. Use `pending resume ID --file SELECTOR=PATH` for saved imports and installed releases; these identifiers are shown in the respective diagnostics.

## Distribute an archive or publish an update

Use `release init` for signing-key setup, `release stage` for immutable release files and `release channel create` for a local signed channel file after verifying the hosted release. These commands do not upload files. See [publishing](publishing.md) for the deployment sequence. Publishers share public keys through a trusted route; subscribers never need a private signing key.

For an empack-managed server release, run `empack instance launch --server -- java nogui`. Java is selected from your local PATH; the completed release supplies the verified JAR or loader argument-file path. Add `--check-updates` before `--` for an explicitly enrolled subscription. Changing Java or updating empack remains a local operator action.

`build modrinth --updates platform` and `build curseforge --updates platform` produce platform-targeted archives. They do not upload a project or associate a recipient's instance with one.

Upload the artifact and install it through the platform's project/version interface to obtain platform updates. Importing the archive directly remains a snapshot.

Modrinth platform exports reject unsupported hosting download domains; ordinary snapshot mrpacks may still use other HTTPS hosts.

## Build a native installation source

Use this advanced output for a caller following [manual instance installation](instances.md#install-a-local-snapshot). For ordinary Prism use, build a Prism ZIP instead.

Set stable pack identity and runtime requirements in `empack.yml`:

```yaml
schema: 6
pack:
  id: my-pack
  name: My Pack
  version: "Autumn Update"
runtime:
  minecraft: "1.21.1"
  loader: neoforge
  java: {preferred: 21}
build:
  default: [native]
  profiles:
    native:
      target: empack
      delivery: bundled
      environment: both
      updates: snapshot
      format: zip
sources:
  exclude:
    - private/**
```

For custom installation policy, add `empack.bindings.yml`:

```yaml
schema: 1
bindings: {}
policies:
  config/server-defaults.toml: seed
```

`empack build --profile native` writes `dist/<name>-<version>-empack-bundled.empack` using the configured archive format. Reference delivery uses an `empack-references` suffix.

Native recipes share verified acquisition, missing-download continuation and combined publication with the other consumers. They preserve optional choices for installation.

Extract the archive, then select its `release.json` with `instance install` and the payload SHA-256 printed by the build. The digest names the JSON payload, not the surrounding archive.

Side selection applies the matching override layer. Local snapshot selection does not enroll a publisher.
