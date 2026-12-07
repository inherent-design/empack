# Repository instructions

## Markdown formatting

Keep Markdown prose unwrapped; do not insert line breaks to meet a fixed width. Preserve intentional hard breaks and code blocks. Run `mise run format:markdown` after Markdown edits and `mise run format:markdown:check` to verify.

## Worktree placement

Keep additional worktrees beside the main checkout, under the main worktree’s parent directory. On this host, main is `~/production/mc/empack/main`; use `~/production/mc/empack/<task>` for a new worktree, with a task-named branch. Check existing worktrees before creating another. Do not scatter worktrees through temporary directories, `.git` captures, or personal task stores. Remove finished worktrees and merged branches only after checking for local changes, readers, and retained evidence.

## Personal task continuity

Keep personal goals, checkpoints and selected captures in Moment. For adopted work, attach using the current project location, select the relevant context/incident and read its continuation. Existing `.git/goals`, archived-goal and checkpoint files may be migration pointers; follow their canonical target rather than maintaining a second editable copy.

Keep native goal definition/state and Moment incident state distinct. Reading, saving or migrating an intent does not activate it; preserve completed, deferred and proposal-only work until the owner invokes it. Keep maintained specifications and project documentation in the repository. Preserve native recovery inputs, active worktrees and build/instance consumers at their required locations; task-state adoption is not permission to move or delete them.

## Review and verification scope

Use [checks for the affected behavior](docs/testing.md#choose-the-checks-for-your-change) and the existing verification registry. [Review scope and markers](docs/review-scope.md) identify prose to consolidate; preserve program assertions, useful automation, and required admission checks.

## Documentation and interface copy

Follow [Writing and information ownership](docs/writing.md). Complete the reader's task before introducing internal mechanisms. Keep one owner for each fact, preserve contract and historical evidence, and check examples against the actual CLI or API. Human and AI users share these maintained references; do not create a second command manual or claim an unimplemented agent interface.

Name actions for their effects and keep default output concise. Preserve known changes, partial results, uncertainty, recovery conditions, machine fields, diagnostic codes, and exit semantics. Check links and affected help/rendering behavior after wording changes. Documentation changes do not authorize feature, dependency, live-instance, or publication changes.
