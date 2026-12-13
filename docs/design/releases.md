# Native release distribution and trust

A native release is a portable, exact installation description. A channel selects one immutable release without granting arbitrary code execution or tool updates.

## Release payload

| Field                  | Type                       | Contract                                                               |
| ---------------------- | -------------------------- | ---------------------------------------------------------------------- |
| `schema`               | Integer                    | Strict release schema version                                          |
| `pack`                 | `PackId`                   | Stable pack identity; display names cannot substitute                  |
| `version`              | String                     | Human-readable label, not ordering or integrity evidence               |
| `runtime`              | Exact runtime requirements | Minecraft, loader and supported launch requirements                    |
| `files`                | Logical file records       | Roles, original assertions, destinations, side and choice requirements |
| `choices`              | Stable choice definitions  | Defaults, alternatives and constraints                                 |
| `require_subscription` | Boolean                    | Require explicit live local publisher enrollment before activation     |
| `server_launch`        | Optional typed entry point | Required managed JAR or platform argument-file paths                   |
| `minimum_engine`       | Version requirement        | Compatibility gate checked before effects                              |

Host paths, signing keys, credentials, cache entries and operation journals are excluded. References retain provider-qualified exact identities or approved URLs with expected digests and sizes.

A complete release can use several providers. Computed export hashes do not replace original source assertions.

Immutable asset references belong to individual files through `source` or the optional `asset` field; there is no top-level asset map.

`ReleaseId` is SHA-256 of the exact UTF-8 payload bytes. Serialization is deterministic: map keys have a prescribed order, sets are sorted, integers use canonical decimal spelling and duplicate JSON keys are rejected. Verifiers hash received payload bytes; they do not parse and reserialize before checking identity or signatures.

## Signed envelopes

Use Ed25519 signatures over domain-separated exact payload bytes. The signed context includes the envelope kind and schema so a release signature cannot authenticate a channel or tool manifest. The envelope carries the encoded payload, algorithm, key identifier and signatures. Parsing is bounded before cryptographic verification; validation rejects duplicate fields, unknown algorithms and ambiguous encodings.

A key identifier refers to an explicitly enrolled public key; it is not itself a trust anchor. Interactive enrollment shows the pack, origin and key fingerprint. An unattended host must receive trust configuration out of band. Downloading a key from the same untrusted channel does not establish publisher identity.

Publisher authentication, original source integrity and local write authorization remain separate proofs. The public API exposes `AuthenticatedRelease` only through the verifier, never through a deserializable boolean or public unchecked constructor.

## Channels

| Field            | Type                           | Contract                                                     |
| ---------------- | ------------------------------ | ------------------------------------------------------------ |
| `pack`           | `PackId`                       | Matches the installed/subscribed pack                        |
| `channel`        | Channel name                   | Matches the explicit subscription                            |
| `sequence`       | Unsigned integer               | Monotonically increasing within the subscribed trust context |
| `release`        | Release ID, URL and byte bound | References one immutable payload                             |
| `minimum_engine` | Version requirement            | No automatic executable replacement                          |

Persist the highest authenticated sequence in protected local state independently of the installed release. Reject a lower sequence and a same-sequence different payload. Explicit managed rollback does not reduce that floor. Failed content acquisition can retry the same authenticated release without advancing installation.

Trust rotation requires a transition authenticated by an already trusted key and proof of the new key, or explicit local reenrollment. Removed/revoked keys cannot authorize new updates.

An unchanged channel remains authorized without periodic renewal. Offline revocation cannot be discovered until new authenticated trust information arrives.

Signed metadata does not solve a compromised signing key without an independent trust recovery procedure.

## Hosting and acquisition

Write immutable assets and release envelopes first; verify that they are available before publishing a channel pointer. A consumer verifies channel identity, signature and sequence, then release identity/signature, then acquisition assertions.

Redirects retain HTTPS and origin policy. Auth headers never cross origins implicitly.

Local explicitly selected snapshots use a caller-approved release digest and do not create a subscription as a side effect.

## Program delivery

Pack updates and tool acquisition have separate trust roots, version policies and execution grants. Managed Prism and server distributions include the Java 8-compatible [bootstrap](bootstrap.md), which selects the exporter's exact native empack version from a distribution-local executable, its verified cache or the fixed official release service.

Pack interpretation, installation, subscriptions and runtime supervision stay in native empack. Recipients need suitable Java but no global empack installation.

Standalone bundled snapshots and platform archives keep their own launch workflows.

A pack release's minimum-engine requirement reports incompatibility; it cannot choose an executable download source or replace the engine selected by the launcher. The bootstrap does not upgrade a global installation. Changing a distribution's selected engine requires rebuilding its launcher integration with that engine. The bootstrap contract owns acquisition, verification, cache and lifetime details.

## Wire encoding

Release payloads use schema `2`; nonexpiring channel payloads also use schema `2`. Both are strict JSON structs.

Fields have one prescribed writer order. Release files sort by logical key, choices by key, choice alternatives lexically and assertions by algorithm.

Download alternatives retain priority order. Readers reject duplicate or unknown fields; they hash the received bytes without reserialization.

The release payload limit is 16 MiB and the channel payload limit is 16 KiB.

The envelope fields are `schema`, `kind`, `payload` and `signatures`. Payload bytes, key fingerprints and signatures use lowercase hexadecimal without whitespace or prefixes.

Each signature has `algorithm: ed25519`, a SHA-256 public-key fingerprint in `key`, and a 64-byte `signature`. At most sixteen distinct keys may sign an envelope.

A release signature covers `empack.release.v1` followed by a zero byte and the exact payload; a channel uses `empack.channel.v1` with the same separator. Verification uses strict Ed25519 verification and rejects weak enrolled keys.

Channels contain no expiry or issuance timestamp and do not depend on the local wall clock. Publishers change the signed offer when they select another release or alter channel metadata; no renewal is required while it stays unchanged.

Release envelope URLs remain within the explicitly enrolled HTTPS origin. Content-provider downloads have their own acquisition policy; a publisher origin is not a restriction to one content provider.

An authenticated channel proposes a sequence floor. Durable subscription handling must save that floor before acquisition and keep it across rollback and retries.

Release file records distinguish SHA-256 selected-byte identity from `assertions`, which retain original provider digests. Acquisition checks both.

Sources are immutable relative assets, HTTPS alternatives, exact provider selections or manual instructions. They cannot encode workspace paths.

File destinations cannot select instance control files. World content is restricted to initial-only seeds.

File records carry an explicit `layer`: `common`, `common-override`, `client` or `server`. Side layers cannot participate on the other side.

Selection resolves choices before applying overlay priority, so disabling a side-specific optional file exposes its common fallback. Equal-layer duplicate destinations and portable case/Unicode aliases are errors.

Array order never controls replacement.

## Author projection and assets

Native projection consumes the resolved author model and verified content, without reading a foreign package index. It preserves all environment layers and optional branches.

Each file placement has a stable key derived from logical dependency, file role, layer and destination; source locations are never serialized as host paths. Optional boolean groups become `enabled`/`disabled` alternatives, retaining their stable key, default and description.

Conflicting group definitions fail.

`source` records provenance and exact acquisition. An optional `asset` names bundled bytes without replacing that provenance.

Authored local content uses an immutable asset source. Assets are stored at `assets/<sha256>` and deduplicated by bytes; different placements retain independent policies and permissions.

Provider-owned world members carry the archive selection, archive digests/size and exact member path. Archive assertions are never copied into the member's assertion list.

The native archive contains `release.json` and its bundled immutable assets. The writer checks the complete expected inventory independently after encoding ZIP, TAR.GZ or 7z.

Capture, candidate preparation and publication retain their resource reservations and exact input read set. A changed author file invalidates a prepared export.

Export does not create a subscription or sign with an implicit key.

## Durable enrollment and observation

`instance subscribe --pack PACK --channel NAME URL --key PUBLIC_KEY` enrolls explicit Ed25519 public keys for one channel. Public keys use 64 lowercase hexadecimal characters.

The approval preview shows the origin, channel and key fingerprints. Enrollment does not install content or implicitly trust a downloaded key.

The root-bound schema `1` document at `.empack/subscription.json` holds the channel URL, enrolled keys, exact observed envelope and authenticated sequence floor. Retained envelopes must be reverified against current keys before they select release content.

Key revocation cannot be bypassed by an old proof.

`instance trust --key PUBLIC_KEY` replaces the enrolled key set after local approval. `instance trust --revoke-all` disables channel authentication while retaining its sequence floor. Reenrollment and revocation therefore cannot make old channel metadata fresh again. Rotation through explicit local reenrollment does not require a remote key-transition protocol.

`instance check-updates [ENVELOPE]` fetches the enrolled channel when no local envelope is selected. Both paths verify bounded signed bytes against the current enrollment and persist its sequence and exact payload identity.

It does not acquire or install release content. Channel acquisition must complete this publication before admitting content instructions.

A same-sequence identical payload can be retried; a lower sequence or different payload at the saved sequence fails. A late trust edit invalidates the prepared operation.

These control-document changes use the same exact grants, native observations and recoverable publication as other engine operations; they cannot write game files or installation history.

`instance update` composes a fresh channel request and verified offer preview by default. Preview does not execute the observation operation or change its durable floor.

If the verified candidate differs from the recorded floor, the result is an offer-only preview: release content is not fetched and the full installation plan is not prepared. If the exact candidate is already recorded, the host can fetch and prepare that release without applying it.

`--yes` does not change this mode. Missing manual input in a full preview returns input-required without saving pending work.

With `instance update --apply`, the host explains and approves observation before executing its normal recoverable publication. It then fetches and prepares the exact selected release and separately approves its content application.

A declined observation stops before release acquisition; a declined or failed content application retains the saved observation. A global dry run prevents both effects.

Existing validated records supply side and layout; explicit conflicts fail before acquisition. First installation displays its client/game default unless overridden.

`instance update --channel-file FILE` reads an explicit local signed channel offer through the same bounded reader and native observation preparation used by `check-updates`. It retains current enrollment, signature and sequence checks and the same preview/application effects.

The selected offer still supplies the exact remote release URL and asset locations. It cannot be combined with a local release envelope.

An unavailable hosted channel never silently selects this mode or falls back to the recorded offer.

`instance update [ENVELOPE]` is an explicit local release source against the retained authenticated offer, without a fresh channel request. It previews by default and requires `--apply` to install.

Selection verifies the envelope signature, payload identity, size, pack and minimum engine version. Remote acquisition checks the selected durable floor before and after fetching the release.

The selected proof binds the native instance root and exact subscription bytes; it cannot survive key rotation or a newer channel observation. Preparation captures that subscription as part of the publication read set.

A valid signature from another trust context cannot bypass enrolled keys. Explicit snapshots remain separately selected by their expected payload digest.

Remote metadata requests use no provider credentials, cookies or automatic response decompression. Every redirect remains within the initial HTTPS origin; response status, declared size, running bytes and total elapsed time are checked.

Received metadata retains its resource reservation through signature verification. Fetching a release uses the already published channel observation and its exact envelope size bound.

It cannot advance a sequence floor or select a newer release by itself.

Immutable remote asset paths resolve against the authenticated release envelope's directory. Components are encoded as literal path segments; query credentials from the envelope URL are not inherited.

These locators are transient acquisition inputs. Bundled assets are selected independently of provenance: a provider, URL, manual file or archive member with an `asset` uses the publisher's hosted bytes.

Files without bundled assets retain their original acquisition route. The saved release retains its signed relative asset identity and original assertions.

Content transfer still requires the installation's explicit network grant and verifies exact bytes before publication.

## Immutable publisher staging

`release init --key-file KEY` initializes an external native Ed25519 seed for the existing publisher workspace. The key parent must already be private to the user, verified through native permissions.

Preparation creates no key; approved execution uses native entropy and exclusive creation, and never replaces or removes an existing destination. Failure retires only its owned temporary candidate.

Setup prints public identity and deployment instructions, without implicit enrollment or storing private material in project configuration. The key remains an explicit host input to signing commands.

See [publishing](../publishing.md) for setup.

`release stage SOURCE --key-file KEY` reads a directory containing a native `release.json` payload and its selected assets, verifies original assertions, and signs the exact payload. This can be an extracted native archive or the embedded release directory of a managed Prism/server export.

The preview identifies the release, pack, public-key fingerprints and output paths. Signing keys are explicit host files outside both the project and export roots; the CLI accepts a 32-byte Ed25519 seed encoded as 64 lowercase hexadecimal characters.

Keys never enter project documents, distributions or receipts.

Approved staging publishes `dist/releases/<release-id>/release.json` as the signed envelope, with its selected assets at their declared relative paths. Repeating the same publication is harmless.

Existing immutable files must match exactly; changing signatures requires a newly identified release rather than overwriting an envelope already served to clients. Input changes after preparation invalidate the operation.

Unknown neighboring files are not acquired or deleted.

Staging does not change a channel. The hosting layer serves `dist/` over HTTPS; channel creation verifies the hosted release before writing a signed local pointer.

## Channel file creation

`release channel create RELEASE_ID --channel NAME --base-url HTTPS_DIRECTORY` selects an already staged signed release. The caller supplies `--sequence` and one or more external `--key-file` inputs. The base URL serves the publisher's `dist/` directory and has no query or credentials.

Preparation authenticates the staged envelope, checks local immutable assets and captures the existing channel pointer. A previous pointer must authenticate under the supplied signing keys or explicit `--previous-key` public keys.

Its sequence remains authoritative until superseded; calendar age does not invalidate the offer. A new pointer advances the sequence.

Repeating the exact authenticated payload at its existing sequence is allowed. Equal decoded documents with different payload bytes, including whitespace or key-order differences from another valid encoder, require a higher sequence.

Outer-envelope formatting and signatures are independent of payload identity. Authentication of the previous pointer serves ordering and does not require its old engine requirement to remain eligible.

After network approval, execution fetches the exact signed envelope and every unique bundled asset from their HTTPS locations. Shared assets combine their source assertions for one transfer. Missing, altered or unverifiable hosted bytes prevent publication. The complete local read set is checked again before recoverable publication of `dist/channels/<name>.json`.

For deployment by file transfer, upload immutable release files first, run channel creation against the live HTTPS directory, then upload the resulting channel file last. The command prepares local hosting output; it does not upload files or manage a hosting account. A verification failure leaves the old pointer in place.

## Server entry points

An optional `server_launch` value names either `{kind: jar, path}` or `{kind: arguments, unix, windows}`. Every named entry point must resolve to exactly one required managed server file in the release inventory.

This value contains no program, shell command or arbitrary executable-selection policy. Argument-file launches use the local `user_jvm_args.txt` seed before the verified loader arguments.

The same exact release binds runtime requirements, executable content, launch paths and game files, so managed update and rollback cannot keep an older entry point.

The JAR form can also contain `jvm_options: [disable-base64-intrinsics]`. This closed engine-owned option expands, in order, to `-XX:+UnlockDiagnosticVMOptions` and `-XX:-UseBASE64Intrinsics` before `-jar`.

It is admitted only for Fabric with a verified Java minimum of 17 or newer; unknown options and duplicates are rejected. The producer retains the exact supported metadata declaration and requires `>=0.8.8-beta` for this capability.

Empty options are omitted, preserving the existing JAR representation. This field accepts neither arbitrary Java arguments nor an author-selected entry point or classpath.

## Enrollment-bound activation

A release's `require_subscription` flag binds native update policy to the exact payload identity. Empack-managed native, Prism and server recipes set it.

Activation, repair and launch require a non-revoked, root-bound enrollment for the same pack, even when a caller omits the CLI enrollment flag. Preparation captures that record; revocation or replacement before publication invalidates the prepared operation.

An initial snapshot digest still authorizes only the selected bytes. Neither the release nor an exported archive can enroll a key or pick a trusted origin for its recipient.

Snapshot recipes leave enrollment optional.

## Engine prerelease patch compatibility

Engine requirements retain their SemVer comparator bounds. When a requirement explicitly admits a prerelease channel, later patches in the same major/minor and channel may also satisfy it.

For example, `>=0.7.0-beta` admits `0.7.1-beta`; `=0.7.0-beta` and `>=0.7.0-beta, <0.7.1-0` do not. A stable-only requirement does not admit prereleases.

An alpha, another minor line or another major line requires explicit admission. This policy applies equally to signed channel observations and exact release selection.

Native exports default to `>=0.8.4-beta` and raise that floor when a selected capability requires it. An older release that only admits the 0.7 beta line does not implicitly admit a 0.8 prerelease. Rebuild and republish the pack descriptor when changing its admitted engine line; the installer does not rewrite an authenticated requirement.
