# Review scope and cleanup markers

Keep checks that detect a wrong result, unsafe effect, broken workflow, unsupported environment, or unusable interface. Remove repeated review narration from the reading path. Human contributors and authorized automation use the same maintained commands and contracts.

Start with [checks for your change](testing.md#choose-the-checks-for-your-change). A review needs the change, observed checks and outcomes, and material limits. It does not need an agent transcript, another acceptance ledger, or repeated endorsement of a completed check.

## Findings

This audit used source `a79c774f44874431a8cf814dd8d9bc4b3d8657ed`, a structural scan of the script surface, and selected inspection of suite selection, acceptance, requirement admission, CI, reporting, and their negative tests. It is not a statement-by-statement review of every test or a full test run.

The script area contains 91 tracked files, including 34 test and fixture-support files under `scripts/tests`. The registry contains 109 requirements and 678 cases, with 1,744 Rust bindings, 325 Python bindings, 12 doctest bindings, 456 CLI surface bindings, and 13 operator procedures. These are declared inventories, not passing results or numbers of independent user tasks.

The reviewed executable checks have useful consumers. Admission tests reject substituted products, missing observations, wrong roles, changed supporting files, and false success; CI tests preserve selected jobs and platform/feature distinctions. Product tests exercise actual pack workflows, failure recovery, and native effects. No executable test or automation was identified for removal in this review.

The excess is principally presentation:

| Finding                                                                                                                             | Decision                                                                                                                                                |
| ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ordinary development started with dense release/evidence machinery. One isolation paragraph had 2,366 characters before formatting. | Added a short change-based entry and expandable isolation detail. The contracts remain.                                                                 |
| Consumer instructions assumed an agent and repeated delegation assurances.                                                          | Replaced them with one human/automation procedure, retaining actual identity, authorization, fresh-user roles, observations, and resource preservation. |
| General acceptance mixed in a fixed host-profile choice and remote polling cadence.                                                 | Preserved consumer/environment requirements; removed those incidental operator instructions from the general procedure.                                 |
| The development guide repeats a full five-command checklist after a specialized bootstrap procedure.                                | Marked that prose for consolidation into the testing guide. The commands and live checks stay.                                                          |
| Native coverage includes a 2,782-character catalogue of individual parser fixture families.                                         | Marked the catalogue for a shorter summary with links, after retaining unique expectations. No fixture or assertion is marked for deletion.             |

Actual human tasks remain valuable. Startup, recovery, documentation, and publication procedures retain their declared operator roles; recovery and documentation specifically require fresh users. These observations ask whether a person can complete the workflow; an automated consumer run or a well-formed JSON record cannot answer that question. Approved version-specific deferrals remain unchanged.

## Keep and purge markers

[review-markers.json](review-markers.json) is the compact decision list. Its contents do not drive product behavior or admission decisions. CI classifies this exact file as documentation; it creates no new gate. Its KEEP selectors cover the declared source, test, automation, configuration, specification, and review-reference surface. This broad protection is not a claim of detailed semantic inspection of each file.

| Marker  | Meaning                                                                                                                                                       |
| ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `keep`  | Preserve the selected program, test, automation, normative input, or useful reference.                                                                        |
| `purge` | Consolidate only the named prose or its default presentation. Preserve the listed facts and their owner; do not delete the containing file or weaken a check. |

P01 through P03 are consolidated operator wording. P04 moves detail behind progressive disclosure without removing it. P05 and P06 remain marked, not applied. Before applying a remaining marker, check its exact baseline passage, the retained owner, links, and any unique requirement. These decisions authorize no payload, fixture, cache, historical evidence, or recovery deletion.

## Preserve the useful machinery

Keep program and business assertions, public workflow tests, negative cases, environment and product variants, accessibility and plain/redirected output checks, human tasks, and release/security/recovery admission. Useful machine interfaces include exact IDs, schemas, stable commands, JSON, typed outcomes, discovery, and source/product bindings. Their maintenance cost is not evidence that they are redundant.

Keep the [registry](../tests/verification/README.md) as the acceptance owner, [specifications](../spec/README.md) as bounded domain models, and [release verification](releasing.md) as the candidate procedure. Keep run-specific results with their actual source and inputs. A current guide should link to these owners rather than copy their entire protocol.

## Workflow follow-up and limits

Run [47893649352](https://github.com/inherent-design/empack/actions/runs/47893649352) failed after the earlier documentation rewrite. The documentation test still read the native YAML example from its former page; rustdoc bindings still selected line 18 after the example moved to line 27. These guards were retained. The subsequent workflow follow-up repairs both references and adds a shared `mise run check:docs` task for local use and early CI feedback. Only the exact non-runtime marker file is added to documentation-only change selection; unknown files still select native checks.

The audit pass changed no program code, test assertion, binding, required matrix, approved deferral, or workflow. The later follow-up changes test locations, extends existing workflow/selection regressions, and wires the shared documentation task into CI; it does not remove an assertion or product variant. Local checks are recorded with their actual tested snapshot. A prior failed run does not become green through these source changes; the updated hosted workflow has not run.

No new release, full native matrix, consumer application, human study, or hosted CI execution is claimed. P05 and P06 remain marked for prose consolidation only.
