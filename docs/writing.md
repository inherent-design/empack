# Writing and information ownership

Help the reader finish a task before explaining the machinery behind it. These rules apply to documentation, project descriptions, public API guidance, command help, and diagnostics.

## Stay with the reader

Write for a pack author, recipient, contributor, or integration developer who wants a result. Keep that context through the passage; introduce internal mechanisms in a separate paragraph or section when the reader needs them.

Use one to four sentences per ordinary paragraph, usually about two. Paragraphs establish context and explain connections; lists carry steps, choices, or related descriptions.

Keep list grammar natural and broadly consistent. Use tables for meaningful requirements, quantities, differences, or a qualitative spectrum, rather than dressing up a navigation list.

Use familiar words, precise verbs, sentence case, and Oxford commas. Cut hype, repeated caveats, dramatic fragments, and technical qualifiers that do not help a decision; keep conditions and uncertainty that do.

## Give each fact a maintained owner

The README explains the product and a complete first task. Task guides explain prerequisites, actions, expected files or results, and recovery; command and manifest references own exact syntax, defaults, and effects.

Design/API references and executable specifications own their technical contracts. Development and verification guides explain how to change the implementation and check the resulting products, with links to the actual registry and source owners.

Keep AGENTS and CONTRIBUTING focused on durable working rules and entry routes. Human and AI contributors use the same commands and references; neither needs a competing manual.

Store intents, proposed work, one-off findings, cleanup markers, and personal checkpoints in Moment. Keep maintained product guides, implemented contracts, executable specifications, and proof sources in the repository, without placeholder pages for moved plans.

Link to deeper explanations instead of repeating them across guides. Preserve a short warning beside a destructive or surprising action, and keep attributable history distinct from current guidance.

## Teach through a complete task

Give the starting directory, required tools and inputs, actual command, expected result, and a way to check it. Label fragments and placeholders; a signature or empty descriptor is not a working example.

Finish the ordinary path before introducing alternatives or implementation detail. A pack author should meet the manifest and lock through editing and exporting a pack; installing a packaged CLI should not require reading the contributor toolchain.

Keep current instructions evergreen. Versions belong where they define compatibility, an API or schema boundary, reproducible inputs, a migration, explicit release writing, or historical evidence; do not remove information that supported users still need.

Separate exact build pins and verified content identities from runtime admission. Prefer supported compatible update families, with coherent fallback or disablement for optional integrations; retain mandatory APIs, security boundaries, and meaningful failures after effects begin.

## Name actions and outcomes precisely

Name the actual effect: inspect, preview, export, install, apply an update, or verify files. `sync` reconciles authored requests; `update` previews dependency changes; `instance update` previews a distributed pack update. Neither updates the Empack executable.

Default output answers the command's question, while details explain its decisions. Show a useful name alongside the exact identity when validated metadata is available. Keep the identity when that optional label is missing or blank.

Trace displayed facts from their source through selection and the report before changing the caption. Current, selected, latest compatible, and latest overall are different observations; a different selection is not necessarily newer.

Keep failed, incomplete, unattempted, unavailable, and routine unchanged results distinct. Detail visibility and routine-hold visibility are separate controls, so diagnostic expansion must not bury actionable findings under unchanged rows.

| Outcome                         | Meaning to retain                                                                                               |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| Files published; cleanup failed | The completed change and the separate cleanup problem; inspect remaining storage before repeating a write       |
| Update preview finished         | What could change, without claiming installation                                                                |
| A check is incomplete           | What could not be checked and an available next step, without claiming the target is up to date                 |
| The write outcome is unknown    | Inspect the affected state before retrying                                                                      |
| Cancellation requested          | Known completed effects and remaining process or recovery obligations, without inventing rollback or retirement |

Human and machine reports are projections of the same facts. Preserve diagnostic codes, serialized values, report fields, command names, aliases, and exit semantics; never determine behavior by matching a caption.

Keep progress and logs off JSON stdout. Plain or redirected output must stay readable without color, and progress must describe actual observations rather than inventing totals or retaining a misleading first-item label.

## Rewrite, assess, and revise

Complete each selected document's rewrite, source and reader-path assessment, and revision before moving to the next. A source-backed no-change decision is useful when the existing material already serves its task.

Review the combined discovery-to-result path for pack authors, recipients, contributors, and automation. Check real examples, local paths and anchors, generated owners, metadata, affected help, and narrow or redirected output; a valid link does not establish correct behavior.

Run the relevant [documentation and behavior checks](testing.md#documentation-checks), then inspect the combined diff. Record actual outcomes and limitations in the task's evidence rather than adding another permanent review document.
