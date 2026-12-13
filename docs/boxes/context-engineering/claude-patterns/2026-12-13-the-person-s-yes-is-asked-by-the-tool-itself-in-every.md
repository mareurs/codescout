---
kind: entry
status: promoted
title: The person's yes is asked by the tool itself, in every permission mode
closed: 2026-12-13
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:marked_by codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:promoted_to codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: operator
promoted_to: knowledge/horizon/2026-12-13-the-person-s-yes-for-an-action-is-asked-by-the-tool-through
retrieved: 2026-12-13
source: Claude Code/PublishPlugin; claude-artifacts/delete_artifact
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `PublishPlugin`: "Nothing is sent before their yes, in any permission mode; where nobody can be asked, the tool refuses." `delete_artifact`: "the user is asked to confirm each call."

**Pattern:** confirmation in the tool, not in the model's judgment. Where no person can answer, the safe result is a refusal.

**Promoted to:** [[2026-12-13-the-person-s-yes-for-an-action-is-asked-by-the-tool-through]]

**codescout:** partial. `codescout index` (CLI) asks `Index it? [y/N]` on a terminal and, without one, refuses: "Refusing to index without a confirmation. Re-run with `--yes`" (`src/cli/index.rs:60-97`). But an agent can pass `--yes` itself. MCP elicitation exists (`ToolContext::elicit`, `src/tools/core/types.rs:973`) and only `run_command` interactive mode calls it, for stdin (`src/tools/run_command/interactive.rs:192`). The `@ack_*` acknowledgement of a dangerous command is the model's, not a person's.

## Closed

The operator marked it on 2026-12-13 and it became the idea [[2026-12-13-the-person-s-yes-for-an-action-is-asked-by-the-tool-through]] in knowledge/horizon.
