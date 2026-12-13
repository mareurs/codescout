---
kind: entry
status: promoted
title: The person's yes for an action is asked by the tool through MCP elicitation, not given by the model
closed: 2026-12-13
created: 2026-12-13
entry_kind: idea
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
source: operator, 2026-12-13, from context-engineering/claude-patterns
status_since: 2026-12-13
when: later
---

**Valid:** dated 2026-12-13

**Rests on:** [[2026-12-13-the-person-s-yes-is-asked-by-the-tool-itself-in-every]] (the Claude pattern, marked by the operator on 2026-12-13). Claude Code's `PublishPlugin` and claude-artifacts' `delete_artifact` ask the person themselves, in every permission mode.

## Idea

An action that needs a person's yes asks the person through MCP elicitation. The model cannot give that yes for them.

## What exists today

Checked 2026-12-13 at `experiments`:

- `codescout index` asks `Index it? [y/N]` on a terminal and without one refuses: "Refusing to index without a confirmation. Re-run with `--yes`" (`src/cli/index.rs:92`). The agent can pass `--yes` itself.
- MCP elicitation exists (`ToolContext::elicit`, `src/tools/core/types.rs:973`); only `run_command` interactive mode calls it, for stdin (`src/tools/run_command/interactive.rs:192`).
- The `@ack_*` handle of a dangerous command is acknowledged by the model, not by a person.

## What is missing

- The list of codescout actions that need a person, not a model.
- An elicitation for each, and a stated fallback for a client that has no elicitation.

## Costs

- IRON LAW 5, few turns: the person answers before the call goes on.
- A client without elicitation needs a fallback that is not the model's yes.

## What would show it wrong

Persons approve every prompt without reading it, or most clients lack elicitation.

## Closed

**Promoted to:** docs/trackers/capability-proposals.md, CAP-21
