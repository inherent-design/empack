# Writing and information ownership

Help the reader finish a task before teaching the machinery behind it. These rules apply to maintained documentation, package descriptions, API guidance, CLI help, and human diagnostics. Human and AI contributors use the same command and contract owners.

## Put facts where readers need them

| Surface                              | Owns                                                                             |
| ------------------------------------ | -------------------------------------------------------------------------------- |
| README                               | What Empack does, installation, and a complete first-pack result                 |
| Task guides                          | Prerequisites, steps, expected files or results, and recovery for that task      |
| Manifest and command reference       | Exact input syntax, options, defaults, and effects                               |
| Design and specification directories | Authority, identity, persistence, concurrency, accounting, and failure contracts |
| Development and verification guides  | Building Empack, testing changes, and qualifying exact products                  |
| AGENTS and CONTRIBUTING              | Durable working rules and where to find their owners                             |
| Moment and retained run evidence     | Personal goals, checkpoints, observations, and historical results                |

Give each fact one owner. Link to the explanation instead of copying it into every guide. Keep a short warning beside a destructive or surprising action even when its full contract is elsewhere. A proposal, an implemented interface, a passed check, and a public release are different claims.

Write the ordinary contributor and operator path for people first; automated contributors use the same commands and contracts. Put schemas, complete matrices, and failure-policy detail behind a descriptive link or expandable section when they interrupt that path. Reviews need observed results and material limits, not a separate agent transcript or duplicate checklist.

## Teach through complete examples

State the starting directory, required tools and inputs, command, resulting files, and how to confirm the result. Use real options and exported APIs. Label placeholders and fragments; do not make an empty descriptor or a signature-only snippet stand in for a working tutorial. Separate packaged-product use from building Empack itself.

Order a guide by the ordinary path, then choices, troubleshooting, and reference detail. Define terms when the task first needs them. An author should meet the manifest and lock through editing and exporting a pack, before internal plans or publication receipts.

Keep versions where they define compatibility, a reproducible input, a migration boundary, or historical evidence. Routine instructions describe current behavior without a rollout diary. Preserve useful old instructions when supported users still need them. Do not rewrite historical failures as current acceptance.

## Name actions and outcomes precisely

Use the action's actual effect: inspect, preview, export, install, apply an update, or verify files. `sync` reconciles authored requests; `update` previews dependency changes; `instance update` previews a distributed pack update. Neither updates the Empack executable.

Default output answers the command's question. Details explain the decision; JSON retains the full structured facts. Show a technical identity when it helps locate an affected file, dependency, or operation. Keep routine success short rather than printing every successful predicate.

| Observed outcome                        | Wording must preserve                                                                                         |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Files published, staging cleanup failed | The completed change and the separate cleanup problem; inspect remaining storage rather than repeat the write |
| Update preview finished                 | What could change; no claim that it was installed                                                             |
| A check is incomplete                   | What could not be checked and the supported next action; no “up to date” inference                            |
| The write outcome is unknown            | Inspect the affected source before retrying                                                                   |
| Cancellation requested                  | Known completed effects and actual remaining process/recovery obligations; no invented rollback               |

Human wording is a projection of typed facts. Preserve diagnostic codes, JSON fields, command names, aliases, serialized values, and exit semantics. Never determine behavior by matching a caption. Keep logs and progress off JSON stdout, and keep plain redirected output readable without color.

## Review the reading path

Use complete sentences, familiar words, sentence case, and precise verbs. Cut marketing, repeated caveats, unexplained compounds, and implementation-first qualifiers that do not help the decision. A shorter sentence is not an improvement if it drops a condition, effect, or uncertainty.

Read the discovery-to-result path as a pack author, recipient, contributor, and automation author. Check actual examples, local links and anchors, metadata, and affected short/long help. Review narrow terminal output when copy changes wrapping. A link checker proves destinations, not semantics or usability. Run the relevant checks in [Testing](testing.md#documentation-checks); update the source owner of generated text rather than its output.
