# Manifest reference

For an end-to-end task, start with [Pack authoring](authoring.md). This page owns source syntax, selection policy, pins, and build settings. `empack.yml` describes what you want; `empack.lock` records the exact selections Empack resolved.

Edit `empack.yml` to describe your pack. Run `empack sync` to satisfy those requests, then build from the exact selections recorded in `empack.lock`.

```yaml
schema: 6
pack:
  id: workshop
  name: Workshop
  version: "Autumn Update 2"
  authors: [Mannie]
runtime:
  minecraft: "1.21.1"
  loader: neoforge
  java: {preferred: 21}
dependencies:
  openloader: "modrinth:open-loader"
  menu:
    source: "modrinth:fancymenu"
    side: client
  house-rules:
    path: vendor/house-rules.jar
  textures:
    path: vendor/textures.zip
    type: resource-pack
    side: client
    optional: true
build:
  default: [client, server]
  profiles:
    client:
      target: prism
      delivery: references
    server:
      target: server
      delivery: references
      format: tar.gz
```

This is a syntax reference: supply the named local files and replace example projects before using it. For a complete first pack, use the [README walkthrough](../README.md#make-your-first-pack). Keep configuration files under `pack/`, side-specific files under `overrides/client/` or `overrides/server/`, and rendered files under `templates/`. Ordinary configuration does not need a dependency record.

## Project identity and initialization

Initialization establishes `pack.id` once. Initialization recommends Java from the selected runtime; `init --java MAJOR` overrides that preference within the admitted policy. A display name or version change preserves the pack ID. See the [manifest guide](manifest.md) for source-specific declarations and author-only projects.

With explicit Minecraft and loader versions, initialization records those exact choices without consulting a catalog or running Java. Legacy Forge 1.7.10 loader versions may include the `-1.7.10` suffix; empack stores the canonical loader version. When a required version is omitted, initialization uses official catalog discovery. A chosen loader version is recorded in the lock without adding an authored pin. These steps do not prove that runtime downloads are available or that the server will start; build and launch verify their own requirements.

## Sources and pins

A provider source accepts a readable exact selector or canonical ID. The lock keeps the resolved project identity. Sync retains valid selections; `update` deliberately selects newer eligible content. A renamed or reassigned provider slug does not silently change an existing project binding.

Within `dependencies`, a `pin` holds a particular provider version or file ID. This example is a dependency entry, not a complete manifest:

```yaml
menu:
  source: modrinth:fancymenu
  pin: "PROVIDER_VERSION_ID"
  side: client
```

`empack pin menu` records the current locked selection. `empack unpin menu` removes that restriction without selecting a newer file. Pinning removes a dependency's `releases` override because automatic preference does not apply to an exact pin. Unpinning uses the project preference unless you add an override again. Human version names are display labels, not dependency ranges.

A local `path` is the source file, not its installed destination. `add` retains a file already inside the author checkout at that source path; an external file is copied into project storage to keep the declaration portable. World archive imports retain interpreted members as their own sources. Use `update KEY` to install a changed local source. `adopt KEY` records deliberate existing destination bytes; for a separate local source, those bytes must also match the source. Adoption does not install a missing or mismatched payload. A direct `url` normally requires expected content evidence. Add an entry like this under `dependencies`, replacing the address and digest with the file you intend to use:

```yaml
textures:
  url: https://example.org/textures.zip
  sha256: "EXPECTED_64_CHARACTER_SHA256"
  type: resource-pack
  side: client
```

When no independent digest is available, an entry under `dependencies` can explicitly choose first-observed bytes:

```yaml
custom:
  url: https://example.org/custom.jar
  accept-observed: true
```

`accept-observed` applies only to URLs without `sha256` or `digests`. Both the short `url` form and expanded `source: {kind: url, downloads: [...]}` require one of these policies. The first accepted bytes establish an observed identity, not independent authentication. Later sync retains matching locked evidence and rejects changed bytes. `manifest explain` shows which evidence policy applies.

Optional `mirrors` must return the same asserted bytes. Hash mismatches stop the operation. A provider pin cannot constrain a local file or direct URL.

## Selection preferences

This manifest fragment chooses the project preference and one dependency override:

```yaml
dependency-policy:
  releases: stable-and-beta
dependencies:
  experimental:
    source: modrinth:PROJECT_ID
    releases: any
```

Newly initialized packs explicitly use `stable-and-beta`: stable and beta releases have equal priority, and the newest eligible version wins; alpha releases are excluded. Use `any` to include alpha releases with equal priority. Existing manifests that omit the policy keep the legacy `prefer-stable` meaning, which prefers stable releases but can fall back to beta or alpha. Explicit `prefer-stable`, `stable-only`, and `any` settings keep their previous meaning. `stable-only` excludes provider-classified prereleases. These labels describe provider classifications, not a guarantee that a mod works. Preferences govern new automatic choices; changing them does not certify or refresh every retained or exact-pinned selection. Implicit required dependencies use the project preference. `--release-policy` on update or migration overrides preferences for that operation without rewriting authored policy. Exact pins remain exact regardless of project preference. A pinned dependency cannot also declare its own release preference.

## Integration and outputs

Use `empack.bindings.yml` only for non-default destinations, stable file-role selection, archive mappings or installation policy. Keep it in version control alongside the manifest and lock. See [the model reference](design/model.md) for advanced forms and per-side requirements.

`build.profiles` names outputs. Initialization and ad-hoc builds prefer references; use explicit `delivery: references` in hand-written profiles. The schema-6 `prism` and `server` presets retain their original meaning and bundle pack content as fixed snapshots in ZIP archives. Expanded profiles override individual options; `empack build --explain` displays the exact selected recipes. Omit `build` until you need outputs. The pack ID stays unchanged across renames and release labels. `runtime.java.preferred` selects a Java major within the [runtime policy](design/java.md). Initialization recommends the highest admitted major; `init --java MAJOR` selects another admitted major. Unknown compatibility requires an explicit choice and remains unqualified.

Use `empack check --documents` for local validation and lock status, `manifest explain menu` for a dependency’s source, recorded version, policy and placement, and `manifest diff` to see whether changed settings need synchronization. Add `--json` for complete inspection facts; the check report includes normalized settings under `authoring`. Download addresses are omitted from the human explanation because they may contain credentials or signed queries. The lock does not retain old display metadata or build profiles, so this is a constraint comparison, not a historical manifest diff. These inspection commands do not install or update content or contact providers.

Commands preserve unrelated comments and ordering. Existing block declarations remain blocks when adding or removing a pin or changing a loader, source or build profile. If an edited YAML value uses anchors, flow collections or multiline syntax that cannot be changed safely, expand that value into a block mapping and retry. Empack reports the unsupported edit instead of silently reformatting the whole file.

## Editor completion

The repository includes [author schema 6](schemas/empack.schema-6.json) and [bindings schema 1](schemas/empack.bindings.schema-1.json) as JSON Schemas. Configure your YAML editor to associate these local files with `empack.yml` and `empack.bindings.yml`. Keep both schemas in the same directory so their references resolve without a network request.

Editor checks cover syntax, supported fields and source-specific options. Run `empack check --documents` for cross-document references, shared optional choices, portable paths and effective runtime/profile validation. Neither editor validation nor manifest inspection verifies downloaded bytes or provider compatibility.

Inspection summarizes known YAML editing limitations; `--json` lists every affected document path and reason. A dependency explanation names the affected settings for that dependency. A valid flow mapping, alias or multiline value can remain readable while requiring expansion before a targeted edit. These warnings do not modify input or certify every other possible edit. `manifest diff` checks automatic layout and explicit bindings with the same root-satisfaction rules used by reconciliation.
