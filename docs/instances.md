# Manage an installed pack

An installed instance is the game directory a player or server uses. It is separate from the author project containing `empack.yml`.

## Choose how to install

For a `.mrpack`, CurseForge manifest ZIP, or Prism ZIP, use the supported launcher's import command. Managed Prism exports include a preparation hook; keep the complete archive layout and use the launcher normally. For a server archive, follow [Running a server](servers.md).

The commands below are for an Empack-managed installation. Use them when the pack supplies a native release or explicitly enrolled signed update channel. Installing the CLI does not convert an existing launcher-managed pack or grant trust in a publisher.

## Inspect and maintain an instance

Select the extracted instance root, above `game/` or `.minecraft/`, not the author project. For an instance stored at `./instance`:

```sh
empack --workdir ./instance instance inspect
empack --workdir ./instance instance check
```

The first command shows the installed release, choices, and rollback history. The second checks its managed files without repairing or downloading anything. If it reports a problem, follow that diagnostic before launching or updating.

| Task                                           | Command                   |
| ---------------------------------------------- | ------------------------- |
| Restore managed files from the current release | `instance repair`         |
| Inspect or change optional content             | `instance options`        |
| Preview a subscribed pack update               | `instance update`         |
| Apply that update after review                 | `instance update --apply` |
| Return managed content to a retained release   | `instance rollback`       |

[Command reference](usage.md#installed-instances) lists the remaining inspection, launcher-hook, trust, and recovery routes.

`instance options` lists the completed release's saved values and alternatives. Use `instance options --choice KEY=VALUE` to change them. Newly enabled content uses retained asset locations, verified cache entries, explicit `--assets` or `--file` inputs, and exact provider sources.

This command does not select a newer release; repair keeps the chosen values.

Instances default to snapshots. Channel following, publisher trust and offline launch policy require explicit configuration. Platform-managed packs remain under the platform updater; switching authority is deliberate. Empack tool updates are separate from pack updates.

Instance commands preserve worlds, operator data and unowned content. Modified managed files produce a conflict unless a bound explicit resolution is provided. A rollback changes managed pack content, not gameplay history.

### Resolve a file conflict

A file conflict names the affected path and explains the available choices. `--preserve PATH` keeps an existing file as a local override; `--replace PATH` accepts the release version or its requested removal; `--merge PATH=FILE` uses a merged file you prepared.

These paths are relative to `game/` or `.minecraft/`, so use `config/settings.txt`, not `game/config/settings.txt`. A missing file cannot be preserved or merged.

Follow the named instance command to resolve conflicts before launch; `instance launch` does not accept conflict decisions. See [file ownership and decisions](design/instances.md#configuration-and-mutable-data) for the policy.

### Check the installed files

`instance check` verifies the completed release, managed file bytes and supported attributes, accepted overrides, layout and saved subscription state. It does not repair, download, launch, update a channel or clear recovery evidence.

Seed files and initialized world content are player-owned and are not traversed or compared with publisher bytes. An active or unconfirmed managed runtime prevents a successful check; stop it and recheck, and inspect any remaining recovery evidence before acknowledging it.

Use `--details` for individual checks, `--json` for the structured result, or `--quiet` to hide progress. Required failures return an error after reporting useful findings. This does not prove startup or gameplay compatibility.

### Inspect saved state

`instance inspect` shows the installed pack, game directory, exact release, saved options, local overrides and rollback history. An update check shows the signed offer before approval. Saving it records the publisher's update number without installing files; that record remains if installation is later declined or fails. Installation has its own preview and approval.

### Missing downloads

Missing manual downloads can be saved after approval. The command reports the exact file key, byte count and SHA-256 address.

Use `pending list`, then `pending resume ID --file KEY=PATH`; resuming checks the original assertions and instance base before showing a new plan. A preview never saves or removes pending state.

If the base or publisher enrollment has changed, inspect it and explicitly discard the stale recipe before selecting a new operation.

## Install a local snapshot

An instance release is an exact pack snapshot. Building or installing one locally does not publish it or create a GitHub release. The pack version, native release hash and empack engine version identify different things.

Obtain an Empack native archive from the pack author and extract it to `./export`. It contains `release.json` beside its assets. Use the payload SHA-256 supplied with that release, not the archive's checksum. The following example installs into a new `./instance` directory:

```sh
mkdir -p ./instance
empack --workdir ./instance instance install ./export/release.json --sha256 PAYLOAD_SHA256
empack --workdir ./instance instance inspect
```

Select an existing instance directory. `./export` is the extracted native archive; replace `PAYLOAD_SHA256` with the payload digest printed by the build. Assets next to `release.json` are discovered automatically.

Add `--side server` for a server instance. The default `game` layout stores game content under `game/`; `--layout prism` uses `.minecraft/` and writes launcher components.

Normal Prism users should import a Prism ZIP instead of constructing that layout manually. Applying another local snapshot uses `instance install` with its new digest.

## Follow a signed update channel

Publisher enrollment is explicit and separate from snapshot installation:

```sh
empack --workdir instance instance subscribe --pack my-pack --channel stable https://packs.example.org/channels/stable.json --key PUBLIC_KEY_HEX
empack --workdir instance instance update
empack --workdir instance instance update --apply
```

Enrollment saves the channel URL and trusted keys. `instance update` fetches and verifies its latest offer without changing saved history or installed content. If the offer has not been saved, the result identifies the release and explains that an installation plan is not yet prepared. When the exact offer is already saved, the command can preview its file changes. `--yes` alone never applies an update.

`instance update --apply` asks separately to save the authenticated offer and to install the prepared release. Saving the offer advances replay protection even if later acquisition or installation fails or is declined. `--dry-run` prevents both changes.

Use `instance update --channel-file CHANNEL_ENVELOPE` to select a signed local offer while still fetching its exact release and remote assets. It has the same preview/apply and trust rules and never changes the enrolled URL.

To save an offer without installing it, use `instance check-updates [CHANNEL_ENVELOPE]`; without a path it fetches the enrolled HTTPS channel.

`instance update [RELEASE_ENVELOPE]` is the offline alternative: it verifies a local signed release against the already saved offer without fetching a new channel. It still requires `--apply` to install.

Updates infer the validated installed side and layout; explicit conflicting options fail before acquisition. First installation defaults to client/game and prints that selection; choose `--side server` for a new server.

Local assets, verified cache entries, and exact download sources supply its files. Remote immutable assets resolve relative to the authenticated release URL. `--file KEY=PATH` supplies restricted content.

A preview requiring manual files stops without saving waiting work; `--apply` permits saving it for `pending resume`.

For Prism layouts, the same file change applies the content and its exact game/loader component profile. Runtime-changing updates require stopping Prism and restarting it after application so it reloads the component metadata.

## Check for updates before server launch

For an installed, explicitly enrolled **server export**, a local Java runtime can request prelaunch updates. This requires the managed entry point produced by `build server`; a generic `build empack` content archive does not provide it:

```sh
empack --workdir instance --yes instance launch --server --check-updates --allow-offline -- /absolute/path/to/java nogui
```

Omit `--allow-offline` to require a successful channel check. Fallback applies only to channel connection failures or timeouts. Invalid signatures, revoked keys, HTTP errors and failed installation stop launch.

Prism runtime changes require a launcher restart; managed servers apply their new runtime before launch. Empack saves the authenticated update number before acquiring that release.

Preview or declined approval stops the sequence. Launch still verifies the completed files and records runtime ownership. Java remains locally selected; `--server` uses the completed release entry point.

Without `--check-updates`, launch uses the completed release without consulting a channel.

Choose `empack build prism --updates empack` or `empack build server --updates empack` to export a consumer that requires an enrolled channel. Both reference and bundled delivery are supported. Enroll with `instance subscribe` in the extracted instance before its first launch.

The generated consumer checks for updates; it never copies publisher keys into local trust. Managed server updates include runtime files; Prism runtime changes require a stopped-launcher update and restart.

Snapshot recipes remain the default. Native archives support `build empack --updates empack`; their release payload enforces the same explicit enrollment requirement.
