# Authoring contract

Schema 6 describes content requests. Exact provider selections, resolved runtime, files and original integrity assertions belong in `empack.lock`. Parsing and shorthand expansion perform no network requests or filesystem mutation.

## Inputs and ownership

| Input                 | Responsibility                                                                          |
| --------------------- | --------------------------------------------------------------------------------------- |
| `empack.yml`          | Pack identity, runtime request, explicit roots, selection defaults and build profiles   |
| `empack.bindings.yml` | File-role selection, placements, member mappings and installation policy                |
| `empack.lock`         | Canonical source bindings, exact selections, expanded inventory and dependency evidence |

Both author inputs contribute to semantic identity. Their raw revisions protect prepared writes independently. Comments can invalidate a prepared overwrite without changing the resolution. Earlier author schemas fail with a schema-specific error; there is no conversion command or automatic fallback.

## Schema expansion

| Field                         | Meaning and default                                                                         |
| ----------------------------- | ------------------------------------------------------------------------------------------- |
| `pack.id`                     | Stable portable identity, established once during initialization                            |
| `pack.name`, `pack.version`   | Human labels; version labels have no ordering semantics                                     |
| `pack.authors`                | Ordered attribution strings, default empty                                                  |
| `runtime.minecraft`           | Exact requested game identifier                                                             |
| `runtime.loader`              | Family string or `{kind, pin}` for an exact loader request                                  |
| `runtime.java.preferred`      | Preferred Java major within the selected runtime policy                                     |
| `runtime.acceptable-versions` | Explicit extra provider compatibility declarations, default empty                           |
| `dependency-policy.releases`  | `stable-only`, `stable-and-beta`, `prefer-stable`, or `any`; omission means `prefer-stable` |
| `dependencies`                | Logical root requests, default empty                                                        |
| `build.profiles`              | Named output recipes, default empty                                                         |
| `build.default`               | Ordered default profile names, default empty                                                |
| `sources.exclude`             | Existing layer-relative source filtering rules                                              |

A dependency is a qualified provider string or a mapping. Ordinary mappings select exactly one of `source`, `path` or `url`. `type` defaults to `mod`; ordinary placement is automatic and participation is required on both sides. Non-mod archive inputs require explicit content interpretation. Advanced tagged search and multi-file sources retain their existing capabilities.

Provider mappings accept `pin` and `releases`. A pin inherits the provider namespace, must belong to the canonical project, and cannot coexist with that dependency's automatic release preference.

Local and URL mappings reject provider-only fields. URL alternatives use `mirrors` and assert the same bytes with `sha256` or an explicit digest set; downloaded content never replaces an authored digest.

A URL without assertions requires `accept-observed: true`, validated after source normalization for both source spellings. It normalizes to automatic selection for that URL, and encoding writes the acknowledgement explicitly.

Provider and local sources reject that acknowledgement, as do asserted URLs. A matching lock retains its original assertions or accepted observation.

Local sources remain separate from installation destinations. CLI additions preserve project-relative sources or import external files into portable storage; interpreted world archives retain their individual member sources.

`side` accepts `client`, `server` or `both`; it cannot coexist with `environment`. `optional: true` creates a default-disabled choice using the logical dependency key. `optional: {choice: KEY, default: BOOL}` declares durable choice identity. Full per-side requirements remain available and cannot compete with shorthand.

Shared choice keys must have consistent declarations. Optional content still verifies when selected.

World initialization remains a group policy, never per-file replenishment.

## Selection and canonical identity

```text
raw source request
  -> local syntax validation and default expansion
  -> composed integration intent
  -> exact provider lookup, when a new binding is required
  -> canonical source binding
  -> compatible candidate or owned exact pin
  -> required closure and role validation
  -> exact lock
```

A readable provider selector is not a canonical ID. An unchanged selector with an existing binding remains attached to that canonical project, even if the provider renames or reassigns its slug.

A changed source requires a new explicit binding. Search is never a fallback for failed exact lookup.

Without a lock, readable names cannot establish historical identity.

The normalized `DependencySelection` has `Automatic`, `ProviderPin` and `ContentAssertions` variants. Source-specific validation rejects provider pins on manual files and authored content assertions on provider selections. There is no universal dependency version expression. Pack labels and engine protocol version requirements keep their separate meanings.

Automatic policy starts with the schema's omission default, then the project preference and per-root override. New project scaffolds explicitly select `stable-and-beta`; existing omitted policy remains `prefer-stable`. The [manifest reference](../manifest.md#selection-preferences) explains the channel choices.

An operation override applies only to that operation and appears in its explanation. Implicit required dependencies use the project preference or operation override; explicit roots retain their own preference when no operation override applies.

This prevents traversal order from supplying a shared library's policy. Conflicting exact selections remain errors, and pins bypass preference ordering rather than runtime, ownership, or integrity checks.

Sync reconciles authored declarations while retaining valid exact selections. Update discovers eligible changes and prepares a coordinated proposal; `--apply` is required to publish it.

Build consumes a satisfied lock and never refreshes dependency selections. Migration assesses the entire resulting active inventory.

These operations share source, policy and file-role interpretation; their selection and effect policies differ.

Ordinary `update KEY…` preserves author pins. Repeated `--pin KEY=ID` deliberately changes selected provider author roots to exact versions in their bound namespaces.

The key must belong to the requested group, and the final `=` separates the provider ID so logical keys can contain `=`. Unknown keys, duplicates, manual files, and transitive-only records cannot acquire author pins through this input.

An exact pin replaces that root's automatic `releases` preference. Other source selectors, placements, requirements, policies, and pins retain their meaning.

Preparation checks the complete resulting inventory and still requires retained dependents in the same request. Preview distinguishes author-pin edits from changed or retained installed selections.

Default batches publish together. Explicit independent batches preserve blocked groups' prior pins.

Editing `empack.yml` or bindings directly makes the prior resolution stale. `sync` reconciles those author changes; it may require provider resolution or an explicit dependent group. `update --pin` starts from a current resolution, so use it before hand-editing pins when selecting a coordinated upgrade. Inspect a stale project's constraints with `manifest diff` or `manifest explain KEY`; deleting the lock or changing its revision is not reconciliation. A changed runtime can require deliberate [migration](assessment.md#runtime-candidates). Native input changes during preparation and publication recovery remain different failures.

Java selection and known compatibility limits follow the [shared Java policy](java.md). A preferred major is separate from the admitted range and the local JVM.

## Build profiles

`prism` expands to client, bundled, snapshot, ZIP. `server` expands to server, bundled, snapshot, ZIP. Expanded profiles use `target`, with optional `delivery`, `environment`, `updates` and `format`.

All supported consumer combinations retain their recipe validation. Presets are fixed by schema, not tool version or profile name.

Initialization and import scaffolds write explicit reference profiles instead of these bundled presets. Ad-hoc recipes also prefer references.

Explanation and execution use the same expansion and selection.

An author-only project is valid without profiles. Building requires a selected configured profile or an explicit ad-hoc target. Empack update authority never implicitly enrolls publisher trust. Secrets and channel sequence floors do not belong in authoring documents.

## Editing and inspection

Semantic edits modify the affected YAML nodes and preserve unrelated comments, ordering and formatting. Edit comparisons retain authored block forms for dependencies, loader requests, profiles, sources, environment requirements and optional choices. Formatting is explicit, not a side effect of dependency resolution. Duplicate keys, unknown fields, conflicting shorthand and inapplicable options fail before network work, with the document path in the diagnostic.

`check --documents` validates both author documents and any present lock locally. A missing lock is reported without claiming resolved dependencies; a stale, invalid, or unreadable present lock fails.

Default `check` also requires a current lock and verifies recorded relationships and applicable local content assertions. Passing applicable checks can still leave manual metadata or unmaterialized references explicitly unverified.

`check --online` checks fresh provider metadata for every exact locked provider selection, including retained dependencies. Missing requirements and participating conflicts fail without selecting latest versions, acquiring payloads, or repairing files.

These are metadata and content checks rather than startup acceptance. The [user guide](../updates.md#check-current-selections) owns command scopes and exit behavior.

`manifest explain KEY` reports effective source, URL evidence policy, preference provenance, requirements, bindings, and available selection. It uses synchronization's project-level root-satisfaction rules, including automatic layout, and reports known YAML editing restrictions without rejecting otherwise valid input.

`manifest diff` compares current authoring constraints with the available lock. It cannot predict a resolved candidate or reconstruct old display metadata and profiles absent from that lock.

Document revision and selection satisfaction are separate facts. A display edit can make `lock_status` stale while `selection_satisfied` stays true; synchronization can rebind that metadata without selecting content.

Source, pin, automatic content-directory, or placement changes can make a selection unsatisfied. The explanation reports that constraint before synchronization; inspection neither contacts providers nor verifies payload bytes.

`pin KEY` records the current exact provider selection and removes its automatic preference. `unpin KEY` returns to project preference while retaining the selection; neither refreshes files.

Pin edits capture and publish author documents only. They preserve every locked file, provider selection, graph edge, and runtime, and stale raw input still refuses publication.

Unsupported changed YAML syntax is an explicit editing failure, never a reason to reformat unrelated content. Existing inline integration keeps its document ownership, and a retained lock entry alone never authorizes deletion after its root is removed.

Display metadata and output-format edits do not select provider versions. Runtime, source, selection and binding edits invalidate the corresponding evidence. Every prepared mutation still captures both raw author inputs and uses the existing verified publication boundary.

## Conformance

Short and expanded forms normalize identically. Tests exercise renamed provider slugs, changed provider filenames, per-root policy overrides, explicit pins, local source drift, URL digest failures, preserved optional choices, bindings and all output consumers.

Editing one dependency preserves unrelated comments and formatting. Old schemas and invalid field combinations fail locally.

Native tests retain expected-old checks and interruption recovery across both author documents.
