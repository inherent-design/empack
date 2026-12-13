# Maintained specifications

The [operation contract](operations/README.md) closes provisional progress at terminal completion and conserves the driver result and every recorded worker fault independently of the compatible headline. It preserves returned values through failed retirement and prior faults through repeated close. Native worker retirement, typed receipt interpretation, and CLI effect reporting require their separate runtime gates.

Empack owns these development contracts, executable bounded models, and small regression fixtures. They are checked without a sibling checkout, private capture, or proof runtime in the shipped product. [Adoption provenance](adoption.json) identifies the public research revision, original source hashes, license, and deliberately limited adaptation. It also retains the local acquisition revision: all nine selected upstream files are byte-identical at the recorded public revision, so verifying their provenance does not require an unpublished research commit.

The [publication, custody, and retirement contract](publication/README.md) selects durable storage bounds, terminal discharge, conditional reclamation progress, compatibility, and native refinement obligations. Its maintained Lean model proves root safety, idempotent retirement, conditional retirement progress, reservation/charge bounds, single-owner admission, stale-token and live-worker release refusal, preservation of actual charges during reconciliation, and absence of double charging while materializing an admitted peak. Bend independently checks ownership/refusal laws and executes twelve authored reservation cases alongside eighteen payload-policy cases. Complete native root discovery, measured bytes, physical cleanup, restart, and concurrency refinement remain implementation gates; the existing subscription/migration checks do not cover them by implication.

The [subscription contract](subscription/Contract.lean) distinguishes incoming offer admission from saved observation revalidation. An incoming authenticated, compatible offer may advance an older floor.

A saved observation requires exact binding, sequence, and signed payload agreement with its retained floor, current trust, and current engine compatibility. Structural decoding remains available for inspection.

A rejected saved pair never authorizes clearing or lowering its floor; explicit observation authenticates an offered replacement through the normal path.

Lean proves general invariants over typed bindings and natural-number identities. The [Bend model](subscription/Contract.bend) checks corresponding laws and executes the [twelve authored cases](subscription/cases.json).

Authentication, URL/schema validity, cryptography, engine compatibility, and host authority are admitted witnesses in these small models. The Rust regression exercises actual signatures and the production helper using the same independently authored expected outcomes.

Engine and ordinary CLI workflows separately check persistence, refusal effects, repair, and continuation. Model agreement establishes none of those host effects by itself.

Run the fixed selection through the existing verification runner:

```sh
python3 scripts/setup-spec-tools.py
LEAN="$PWD/target/spec-tools/lean-4.34.0-linux/bin/lean" \
BEND="$PWD/target/spec-tools/bend/bin/bend" \
python3 scripts/verify.py specifications
```

The example selects Linux x64; use the installed Lean directory for the current host (`darwin_aarch64`, `darwin`, or `linux_aarch64` for the other admitted hosts). The checksum-pinned installer supports macOS and Linux x64/arm64 and an optional read-only archive cache. Existing matching tools can instead be selected through `LEAN` and `BEND`; the runner checks reported versions and records executable hashes. Native Windows Rust/product checks remain separate; no Windows proof-tool installation is claimed.

The [migration mode contract](migration/Contract.lean) and [Bend model](migration/Contract.bend) require preview for structured migration reports while preserving text application. Four authored mode combinations are shared with the production application regression.

Equal effective modes admit equal outcomes; actual parser tests establish propagation of the global flag before, within, and after subcommand arguments. CLI refusals separately establish empty JSON stdout, diagnostics, and unchanged fixture state.

These models do not implement Clap, environment precedence, provider resolution, or filesystem publication.

The [dependency contract](dependencies/README.md) separates declaration restoration from selection updates and content deletion. Lean proves lock and unrelated-root conservation and general refusal rules; Bend checks eight admission/refusal laws and compares sixteen authored admission/relevance projections. Full-lock equality and a document-only native footprint are independent requirements. The native permission-change counterexample and the public forget/add workflow remain separate refinement gates.

The verification runner retains each attempt's source snapshot, input and tool hashes, proof logs, measured model outputs, and changed-outcome control under `target/verification`. A missing tool, failed proof, changed source, empty/unknown fixture, or differing model result fails the selection. A passing specification receipt is development evidence, not candidate, platform, consumer, or release qualification. Applicable Rust/API/CLI tests and release gates remain mandatory.

Publisher retry has an explicit producer/subscriber agreement contract in `subscription/Contract.lean`: at equal sequence, authenticated payload identity is preserved; higher sequences may advance. Four general Lean rules compare the producer ordering guard with eligible incoming subscriber admission.

Three Bend laws independently check the comparison projection. Previous publisher authentication is separate from current-engine offer eligibility, and envelope identity is separate from payload identity.

Native tests use a preexisting co-signed immutable release, an authenticated noncanonical prior payload, envelope-only changes, explicit key rotation, hosted verification, and the actual subscriber floor. They do not establish public HTTPS delivery or general crypto refinement.
