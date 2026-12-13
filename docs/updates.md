# Check a pack and change versions

Use `check` to inspect the selections you already have, and `update` to preview dependency changes. Run these commands inside the author project, or add `--workdir my-pack` before the command.

Applying an update changes the author project. It does not upgrade the Empack executable or an already installed copy of the pack.

## Preview dependency updates

```sh
empack update --all
```

Review the proposed changes and any blockers. To change one dependency, use its exact key from `empack.yml`, such as `sodium`:

```sh
empack update sodium
empack update sodium --apply
```

The second command prepares the change again and asks for approval. A preview is not a saved plan to execute later.

Select dependency keys or `--all`. The report separates version checks from the proposed file changes, so a successful version lookup can still lead to a blocked update.

Use `--json` for the structured preview, including planned content and file attributes. JSON cannot be combined with `--apply` or `--details`; a blocked or incomplete preview can return useful findings with an unsuccessful exit status.

`--apply` is required to change the project; `--yes` alone does not apply an update. Each application prepares a fresh proposal rather than executing a saved preview.

`--all` selects explicit author dependencies. Retained libraries are checked as context rather than independently upgraded.

### Keep or change exact pins

```sh
empack update sodium --release-policy stable-only
empack update sodium iris --pin sodium=VERSION_ID --pin iris=VERSION_ID
empack update sodium iris --select
```

`VERSION_ID` is the provider's exact version/file ID, not its display version. Replace the keys and IDs with the choices you reviewed.

Ordinary updates retain author pins. `update KEY… --pin KEY=ID` explicitly changes the selected pins together, with the same approval and dependent checks; an exact pin takes precedence over that dependency’s automatic release preference.

The preview distinguishes edits to pin settings from changes to selected files, then reports changed and kept dependencies separately. After editing author files or bindings directly, use `sync` to reconcile those settings instead; see [selection and canonical identity](design/authoring.md#selection-and-canonical-identity).

Use `update KEY… --select` to choose observed versions for named provider dependencies. The menu includes versions matching the pack's Minecraft and loader, labels prereleases and marks the installed version.

Choosing deliberately pins that dependency and can override its automatic release preference. For a pack using `stable-and-beta`, alpha releases are absent from the menu unless you explicitly supply `--release-policy any`.

It still only previews unless `--apply` is present. The printed `--pin` command repeats the choice without reopening the menu.

Selection requires an interactive terminal; it cannot be combined with `--yes`, `--all`, `--pin` or `--json`. Local and URL sources use their ordinary update path.

### Read the findings

The report shows current and selected versions alongside available comparison information. “Latest” is scoped to the pack’s Minecraft and loader; “Latest (all)” can belong to another runtime, so neither line is a promise that the complete pack works together.

- `UPDATE`: your settings select a different version; publication order may be unknown
- `CHANGE`: the available publication dates establish that your settings select an older version
- `HELD`: a pin, dependency constraint, or other policy keeps the selection
- `FAILED`, `INCOMPLETE`, or `NOT CHECKED`: a lookup failed, evidence is missing, or the check was not attempted

Missing optional version labels fall back to the exact provider identity. Version names are not compared as semantic versions to infer which publication is newer.

A targeted check such as `update sodium` shows why that dependency is kept. Routine same-version holds stay hidden even with `--details`; add `--held` to include them, while meaningful holds and failed checks remain visible.

Use `--details` for version choices and check information. Incomplete proposals expand relevant diagnostics automatically; `--no-details` suppresses that expansion without hiding essential errors.

`--json` retains every row and the complete structured report. Use `--quiet` to hide progress on stderr; a missing progress update or an unknown result does not establish that a dependency is up to date.

Version choices follow your Minecraft, loader, pins, and release preferences. Empack checks required dependencies and reports known mod conflicts; update preparation checks the proposed files separately. See [assessment semantics](design/assessment.md) for the scope and limits of these checks.

### Change Minecraft or loader requirements

For a project deliberately moving to Minecraft 1.21.2 with Fabric:

```sh
empack --dry-run migrate --minecraft 1.21.2 --loader fabric
empack migrate --minecraft 1.21.2 --loader fabric
```

Review a disposable copy before applying runtime changes to a pack in use. Choose the actual game and loader you intend to support; this example does not establish that your mods support that combination.

A migration preview checks the proposed runtime and file changes while preserving the author files. Use `--dry-run --json` for a structured preview, including native blockers.

Applying without `--dry-run` resolves again and requires approval of the native changes. Referenced payloads are verified when acquired; a metadata preview does not establish that those bytes are available or runnable.

Valid locked selections stay selected. Use `--loader-version` for an exact loader and repeat `--accept-version` for explicitly accepted alternative game versions; the candidate replaces the previous alternative list.

Replacing a project requires `--replace KEY=modrinth:CANONICAL_ID` or `KEY=curseforge:NUMERIC_ID` and deliberately resets that root to compatible version policy. It does not convert configurations, worlds or private files.

Add `--materialize` to acquire referenced bytes. Missing manual content can be saved and resumed with `pending resume ID --file KEY=PATH`. Changes to the author project invalidate the saved request. See the [assessment contract](design/assessment.md) for ranking, evidence limits and publication rules.

## Check current selections

Use `empack check` to validate author files, bindings, the current lock, recorded dependency relationships and applicable local content assertions. This checks the selected state; it does not choose upgrades, repair files or create a new lock.

Checks are independent diagnostics. Build, update and installation enforce the checks required for their own actions; they do not require a preceding `check`. Use an online check to audit the current exact selections, and an update preview to investigate a proposed replacement. Neither command needs the other to populate a cache.

- `check --documents` checks author files and any present lock without reading pack content or contacting providers. Author-only work without a lock can pass this scope; missing resolution is reported. A stale or invalid present lock fails.
- `check --online` also fetches fresh metadata for every exact locked provider selection, including retained dependencies. It checks required relationships, participating incompatibilities and comparable file assertions. It does not search for newer versions, select missing dependencies or download pack content.
- Default and online checks require a current lock. Missing local sources or changed materialized bytes fail. Unmaterialized remote/manual references and unavailable manual dependency metadata are reported as unverified; they are not silently installed or treated as fresh evidence.

Required failures or incomplete required checks return an error after presenting useful findings. `--json` emits one structured report even when validation fails; diagnostics remain on stderr. `--details` includes successful checks and references, and `--quiet` hides progress. Documents and online scopes are mutually exclusive. None of these checks establishes startup or gameplay compatibility.

Use `manifest explain KEY` for one dependency's effective source, policy and placement, and `manifest diff` to compare authoring with the recorded lock. Use `update --all` to investigate a proposed upgrade instead of checking the current selections.
