# Repository instructions

## Markdown formatting

Keep Markdown prose unwrapped; do not insert line breaks to meet a fixed width. Preserve intentional hard breaks and code blocks. Run `mise run format:markdown` after Markdown edits and `mise run format:markdown:check` to verify.

## Worktree placement

Keep additional worktrees beside the main checkout, under the main worktree’s parent directory. On this host, main is `~/production/mc/empack/main`; use `~/production/mc/empack/<task>` for a new worktree, with a task-named branch.

Check existing worktrees before creating another. Do not scatter worktrees through temporary directories, `.git` captures, or personal task stores.

Remove finished worktrees and merged branches only after checking for local changes, readers, and retained evidence.

## Personal task continuity

Keep project intents, proposed release scope, plans, audit findings, cleanup markers, personal goals, checkpoints, and selected captures in Moment. Do not add repository copies or placeholder documents for them. For adopted work, attach using the current project location, select the relevant context/incident and read its continuation. Existing `.git/goals`, archived-goal and checkpoint files may be migration pointers; follow their canonical target rather than maintaining a second editable copy.

Keep native goal definition/state and Moment incident state distinct. Reading, saving or migrating an intent does not activate it; preserve completed, deferred and proposal-only work until the owner invokes it. Keep product guides, implemented design/API contracts, executable specifications, and proof sources in the repository. Preserve native recovery inputs, active worktrees and build/instance consumers at their required locations; task-state adoption is not permission to move or delete them.

## Review and verification scope

Use [checks for the affected behavior](docs/testing.md#choose-the-checks-for-your-change) and the existing verification registry. Preserve program assertions, useful automation, and required admission checks when consolidating review prose.

Before creating or pushing a release tag, follow [Release verification](docs/releasing.md), including its candidate-naming rule and the reviewed workspace release target.

## Documentation and interface copy

Follow [Writing and information ownership](docs/writing.md). Stay in the pack author's, recipient's, or developer's context until a paragraph or heading makes the transition clear.

Use short paragraphs, natural lists, and tables only for useful comparisons. Keep procedures evergreen, retaining versions when they define compatibility, reproducible inputs, or historical evidence.

Finish each document's rewrite, source and reader-path assessment, and revision before advancing to the next. Keep each contract in its existing owner, check examples against the actual CLI or API, and preserve attributable history. Human and AI contributors use the same references and commands.

Name actions for their effects and keep default output concise. Preserve known changes, partial results, uncertainty, recovery conditions, machine fields, diagnostic codes, and exit semantics. Check links and affected help/rendering behavior after wording changes. Documentation changes do not authorize feature, dependency, live-instance, or publication changes.

## Dependency admission

Follow [Dependency and tool maintenance](docs/dependencies.md). Keep reproducible build pins and exact content identities separate from runtime admission; prefer supported compatible update families with graceful optional fallback, while preserving required APIs, security boundaries, and failures after effects begin.
