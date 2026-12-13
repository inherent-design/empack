# Dependency assessment and runtime migration

`update` previews dependency changes by default, without changing author documents, installed content or persistent operation state. `--apply` permits a separately prepared and approved application. `migrate` resolves a proposed Minecraft and loader request before editing the author project. Both require a coherent current lock.

## Prepared update reports

Default text reports mixed provider, URL, and local source counts from the existing `source_kinds` map. URL and local sources do not participate in provider version checks; a zero Manual catalog count does not expand that coverage. This is selected-source scope, not proof that catalog work completed.

`update --json` returns a schema-1 preview. `requested` lists selected logical dependencies once, including multi-file sources; `source_kinds` distinguishes provider, local, and URL sources.

`discovery` contains provider observations when that phase applies and is null for an entirely local update. Its scope retains catalog keys and the retained-inventory count; completeness and summary concern those observations only.

`proposal` separately reports `ready`, `unchanged`, `blocked`, `incomplete`, or `partially-ready`. Native preparation checks the combined candidate, retained relationships, and file placements before declaring readiness.

A proven unsatisfied exact requirement blocks the requested selection. Missing evidence makes it incomplete rather than proving a conflict or game behavior.

`selected`, `changed_selections`, and `author_pin_changes` distinguish checked keys, changed exact pins or manual assertions, and author policy edits. A local-source refresh can change accepted lock evidence without changing payload bytes.

`file_changes` retains planned paths, content hashes, lengths, and permissions before and after each change. `references` counts slots kept as references.

`independence_unverified` names selections whose incomplete relationship information prevents partitioning. They remain one request group; incomplete metadata alone does not prohibit a complete ordinary operation.

`blocked_groups` and a typed diagnostic explain unavailable preparation. Blocked, incomplete, and partially ready previews fail even when useful discoveries or independent groups remain.

JSON is preview-only. Applying changes requires fresh preparation and approval; the report is neither an execution grant nor a serialized plan protocol.

Interactive selection uses `UpdateAnalysisOptions` with a narrow `UpdateVersionSelector`: a host receives bounded, runtime-eligible observations and returns an offered exact pin. The engine validates that identity and continues the same scan/closure operation with its existing transfer allowance and absolute deadline.

Choosing does not grant publication authority or restart resolution with a new budget. Automatic selection retains only its ordinary best candidates; the full choice list is retained only when requested.

Explicit choices may override release preferences, while payload admission and runtime constraints still apply. The host suspends progress for its existing selection UI and preserves the native capture and approval boundary.

## Update evidence

`ProviderCatalog::analyze_provider_update` uses the same bounded scan for update preparation and retains its exact provider closure. Normalization reuses that evidence and the existing file-role/participation rules without another catalog scan or a fresh transfer allowance.

A normalized provider group is not a complete pack candidate or a native execution grant: combined preparation still checks retained dependents, placements, file conflicts and captured inputs. If discovery or preparation fails, useful independent findings remain available alongside the original typed cause.

An exact selection requested for analysis does not itself edit an author pin.

`ProviderCatalog::assess_updates` supplies internal catalog observations to the update analysis; the CLI serializes them under `discovery` in its schema-1 preview. Each selected dependency has its logical key, human title, canonical provider/project identity and exact current selection. Catalog observations retain human version labels when the provider supplies them.

| Field              | Meaning                                                                                     |
| ------------------ | ------------------------------------------------------------------------------------------- |
| `current`          | Exact locked selection                                                                      |
| `permitted`        | Selection allowed by author pin and requested release policy                                |
| `compatible`       | Best available selection matching the requested game/loader, without the release preference |
| `upstream`         | Most recently published available selection in the observed project catalog                 |
| `catalog_complete` | The bounded available catalog was read completely                                           |
| `reasons`          | Stable codes for pins, policy, incompatibility or unavailable evidence                      |
| `diagnostic`       | Keyed failure context without credentials or download locations                             |

The report records whether all author roots or exact selected keys were assessed, lists those roots, and counts locked selections retained as context. `update KEY…` limits catalog work to those explicit keys; it does not merely hide other rows. Unknown or repeated keys fail locally before catalog access.

Required dependencies can still be queried to validate the selected closure. Retained selections remain compatibility context, not independently scanned roots.

A complete selected assessment is not a complete whole-project assessment.

`summary` derives disjoint machine categories from the row facts: change available, held, unknown, manual, unavailable, and conflicted. Labels do not change exact identity, and a separate count of Minecraft/loader alternatives can overlap those categories.

Human output distinguishes an update from an intentionally older `CHANGE`, failed lookup, incomplete check, and work not checked. It leads with the proposal outcome and checked scope while preserving the same structured observations.

Same-version holds stay hidden even under `--details`, unless `--held` is selected or a single explicit dependency needs its answer shown. Pinned, policy, and dependency holds remain useful findings rather than routine noise.

One effective detail choice applies across provider findings, blocked groups, and unverified-independence names. Explicit details or an actual failed/incomplete check expands them unless `--no-details` was selected; essential failures and recovery consequences remain visible.

Catalog completeness does not establish proposal readiness or joint compatibility. JSON retains complete observations for the selected scope independently of detail visibility.

`release_policy_source` identifies the operation override, per-dependency preference or project default. `compatible_matches_release_policy` compares the Minecraft/loader-compatible observation with the automatic catalog policy choice, before applying an author's exact pin; null means no comparison was established. Detailed human output labels this observation “Minecraft/loader match”; it does not establish compatibility with other installed mods.

Compatible ranking prefers the primary Minecraft version, accepted alternatives in their declared order, then publication time. `prefer-stable` ranks stable first; `stable-only` excludes prereleases, `stable-and-beta` excludes alpha without preferring stable, and `any` considers all channels equally.

These preferences concern provider versions, not subscription channels. Exact author pins stay exact even when the catalog has newer files.

The existing bounded scan also retains observations for the current identity and an explicitly selected or held identity, independently of candidate ranking. Human and JSON fields receive the same validated labels, publication timestamps, and channels without another request or a new catalog cache.

Missing, empty, and whitespace-only version labels use the exact identity fallback. A current record outside the release preference or runtime filter can supply display metadata without becoming eligible for installation.

Parsed publication instants distinguish earlier, later, and equal dates; version names and opaque IDs are never compared as SemVer. A verified earlier selection renders as `CHANGE` with its effective policy or pin, while absent dates make no direction claim.

Malformed fetched timestamps or contradictory metadata for the same exact identity remain provider-evidence failures. They cannot silently supply a confident label or date.

`catalog_validation: runtime-compatible-payloads` identifies the payload-admission boundary. All records retain validated identity, ownership, availability, publication, and channel evidence; available records also validate runtime metadata.

Runtime-compatible candidates validate file roles, names, locators, digests, and declarations. Unrelated historical payloads cannot invalidate an eligible candidate merely because their files would fail native placement here.

Explicit selection or runtime eligibility triggers the payload checks. Unavailable records remain metadata observations, and `upstream` is not a verified downloadable distribution.

Provider decoding retains a typed field and invariant in `provider_problem` when available, plus canonical project/selection context in `diagnostic`. Structural JSON paths are restricted to known field names and numeric indices; dynamic map keys and raw error values are redacted. Empty collections, duplicate names, unsupported native placement, invalid locators and invalid digests keep their catalog failure classification. Internal model errors are not relabeled to make an assessment continue.

The scan shares a transfer allowance and deadline across roots and the joint closure check. Exceeding a catalog bound fails the scan; a partial page set cannot be reported as the newest selection.

Authentication, throttling, malformed records and unavailable providers remain unknown evidence. Root-local invalid records, identity mismatches and unsupported content leave that row unknown while later roots retain the same cumulative transfer allowance and absolute deadline.

Provider parsers classify malformed external records at their input boundary, including a listed Modrinth version with an empty file list. Internal model errors are not globally reclassified as provider evidence failures.

Authentication, throttling, exhausted bounds and transport failures stop subsequent queries. No failure resets the allowance.

Joint validation requires all necessary root evidence. When root evidence prevents the check, `joint.blocking_roots` names those rows and `joint.reasons` includes `incomplete-root-assessment`. `update` emits useful partial findings before failing when required evidence or native preparation is incomplete; no extra strict-mode switch is needed.

Manual sources have no implicit provider update. Reports contain an observation time and no credentials or download locators.

Catalog progress reports actual root/page observations and required-closure work on stderr. The host keeps the latest pending observation rather than promising to display every fast transition.

Interactive feedback is sampled at most twice per second. Redirected output is plain and samples repeated phases at a five-second cadence, without chunk-by-chunk chatter, percentages, or ETA.

`--quiet` suppresses progress while keeping reports and failure diagnostics. Progress never replaces the terminal result or resets cancellation, byte allowances, or the shared deadline.

Per-root candidates and joint validation are separate. The joint check uses the required-dependency closure, including exact root pins. `joint.state: validated` means the required relationships are complete and consistent. It does not establish that the full retained inventory can be installed together.

The catalog report lists `joint.declared_incompatibilities` between the proposed closure and retained exact selections, including retained reverse assertions. These are provider declarations, not placement-aware conflict decisions.

Disjoint client/server content may satisfy them. `joint.declarations_complete` is false when the scan did not run or reached its output limit or shared deadline. Reaching a bound preserves completed rows and the partial list with a `catalog-limit` or `deadline` reason.

The scan uses the original catalog deadline, including while comparing retained selections. Missing assertions do not prove compatibility.

Update preparation composes the complete candidate and checks actual file participation before publication.

Catalog discovery does not verify new file-role bindings or native destinations. Native update preparation checks those before reporting a ready proposal. Neither establishes runtime startup or gameplay. `blocked` does not prove that no alternative combination exists; this resolver does not perform an unbounded search over version combinations.

## Runtime candidates

`--dry-run migrate --minecraft VERSION --loader FAMILY` composes candidate intent in memory. Loader versions can be explicit; otherwise a valid locked runtime remains selected or the runtime catalog supplies a compatible version. New runtime requests are checked against official game/loader catalogs. `--accept-version` supplies the complete alternative-game list for the candidate; omitting it clears that list.

`--replace KEY=PROVIDER:PROJECT_ID` explicitly replaces an existing provider root. Its logical key, content kind, environment and integration bindings remain.

The replacement uses compatible version policy rather than carrying an exact pin from the old provider project. Unknown keys, duplicate mappings and non-provider roots are rejected.

Empack does not infer replacements across loader ecosystems.

Still-compatible provider pins and original content assertions remain unchanged. Unsatisfied roots use the normal provider/file resolution and closure checks.

Implicit required libraries are revalidated against the candidate runtime. A compatible locked selection stays exact; an incompatible selection is resolved again under the shared catalog budget.

A new exact requirement from a selected root is honored without promoting the library into author intent. Existing logical keys remain stable.

Explicit root pins still require deliberate policy changes. After resolution, sync and migration also check retained provider entries outside the new closure: these entries still ship through their locked placements.

One bounded exact-selection batch shares its transfer allowance and deadline across all remaining entries. An incompatible retained entry blocks the operation with its logical key and instructions to remove or replace it deliberately.

Unavailable or invalid provider evidence also blocks preparation; it is not compatibility proof. No migration deletes unused libraries automatically.

An ambiguous file set or incompatible exact pin stops preparation with a diagnostic; edit the binding or version policy deliberately before retrying. Local content is retained, but its runtime compatibility remains the author's responsibility.

The schema-3 preview report compares the union of current and proposed lock keys, including explicit roots and transitive entries. JSON and text include both exact selections, file roles, destinations, layers, side requirements and one shortest known root-to-dependency reason chain.

It separates retained/changed/added/removed entries from required/newly-required/no-longer-required retained status, and marks explicit replacements and manual compatibility verification. Missing edges prove that an entry is no longer required only when reachable dependency coverage is complete; otherwise the report marks its requirement status unknown.

Before and after runtime selections include the accepted alternative game versions. `--dry-run` never saves pending work or changes the project. Native preparation runs before readiness is reported; the JSON report also carries file changes, remaining references, whether materialization was requested, and a typed native blocker when preparation fails.

A preview may acquire bounded temporary input bytes needed to interpret the candidate. Full materialization and publication require application; listed references do not promise that their bytes can be acquired or launched.

A prepared change remains bound to its captured inputs and is not a promise that a later invocation or runtime will succeed. `--json` requires `--dry-run`; normal application still uses the same native preparation, approval and execution owners.

## Publication and continuation

```text
captured author + bindings + lock
    -> proposed runtime and explicit replacement identities
    -> compatible selections and dependency evidence
    -> coherent candidate intent and lock
    -> native capture and exact replacement preview
    -> approval -> verified publication
```

Each file's before/after evidence includes its logical role, expected size and digests, accepted content observation, acquisition source, and provenance. The report uses the lock's wire representation for these fields, so a changed source or byte assertion remains visible even when the provider pin and destination stay the same.

`SyncRequest::Migration` carries a fresh `ProjectRevision`, resolved candidate and verified acquired content. Its constructor grants no write authority. Preparation rejects unrelated authoring changes, invalid retained selections and stale raw input documents. Publication uses the same native file verifier, exact grant and recoverable multi-document journal as other author mutations.

With `--materialize`, unavailable exact bytes can suspend the operation. Pending synchronization schema 2 retains its migration mode, candidate and original document binding. `pending resume ID --file KEY=PATH` rechecks that binding and the supplied bytes, then requests new approval. The saved candidate does not authorize overwriting a subsequent author edit.

Migration does not port configurations, worlds or private JARs. Java launch checks use the resolved [admitted-major policy](java.md), including its declared preference and finite compatibility limits. Build and test the resulting pack separately before distributing it.

## Failed binding and required lookups

A protective provider-file binding refusal identifies the logical dependency, exact provider selection, requested filename or selector, and bounded available filenames. It keeps the original cause and directs the author to review placement in `empack.bindings.yml` or `empack.yml`; it does not silently choose another file.

Required lookup failures retain the actual parent selection, requested child identity when known, and attempted Minecraft, loader, and release filters. No logical key or missing child selection is invented.

A no-compatible-selection lookup uses `dependency-resolution-required`, while metadata transport retains acquisition classification and its typed cause. Exit classification still follows the original typed cause.

Available-version requests name their metadata stage and exclude response bodies, credentials, and transport locators from diagnostic facts.
