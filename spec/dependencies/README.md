# Dependency removal and declaration restoration

Forgetting removes an explicit author root while retaining its exact lock entries and installed content. A later explicit `add` may restore that absent declaration without update authority only when the complete retained lock is unchanged and the native file plan changes authoring documents only.

An existing direct root, another selection, changed required-edge or source evidence, a permission change, or a missing installed file does not qualify for declaration-only restoration. Normal capture, freshness, grants, verification, and publication remain mandatory.

`adopt` and `update` retain their separate meanings and do not implicitly promote retained transitive selections.

The owning implementations are [the pure addition planner](../../crates/empack-core/src/addition.rs), [native file-plan admission](../../crates/empack-lib/src/engine/addition/native.rs), and [the prepared addition API](../../crates/empack-lib/src/engine/api/addition.rs). `restored_roots` in the preview and receipt identifies declaration-only restorations.

The CLI names that action separately from changing an existing selection. Removing content continues to distinguish retained known required edges, potentially relevant incomplete evidence, and proven-unrelated issues.

Unknown acknowledgement never waives a known required edge; missing metadata does not prove independence.

The [Lean contract](Contract.lean) proves general restoration lock conservation, refusal conservation, unrelated-root preservation, and admission refusal for an existing root, missing selection, changed complete lock, stale basis, missing grant, or installed write anywhere in the observed change list. Its removal rules prove known-edge priority, explicit unknown acknowledgement, and nonblocking complete unrelated evidence. Roots are arbitrary natural identities rather than a four-key universe. An opaque string represents the complete retained lock value; this does not prove Rust serialization, cryptography, or canonical decoding.

The [Bend contract](Contract.bend) independently checks eight admission/refusal laws and executes the admission and relevance projections of [sixteen authored cases](cases.json). The runner assigns distinct complete-record strings distinct natural atoms for Bend equality and compares five fields: restoration admission, membership of the requested root afterward, and the three removal outcomes. Whole-state conservation is a Lean theorem and a separate native regression, rather than a claimed Bend proof of the entire engine. Changed-outcome controls reject an incorrect value in each field; the fixture decoder refuses unknown, missing, mistyped, duplicate, and out-of-bounds data.

The typed retained/fresh/grant/native-footprint observations and the extraction of relevant required or unknown dependencies are admitted witnesses. Actual Rust tests check those owners, including a reproduced permission-change counterexample that semantic lock equality alone missed. The ordinary executable workflow checks first add, forget, read-only restoration preview, restoration, duplicate-root refusal, repeated sync, and preservation of source, installed content, world bytes, and unrelated files. A model pass does not qualify native identity, hidden writes, provider availability, crash durability, all platforms, or final release artifacts.

The maintained model is compared with the attributed historical removal study in [adoption provenance](../adoption.json). The historical fixed-key projection and its old rejected re-add observation remain unchanged in the research repository. Empack's maintained model and runtime regressions qualify the changed product behavior separately. Run them through `python3 scripts/verify.py specifications` with the pinned Lean and Bend tools selected; the normal native and CLI suites remain required.
