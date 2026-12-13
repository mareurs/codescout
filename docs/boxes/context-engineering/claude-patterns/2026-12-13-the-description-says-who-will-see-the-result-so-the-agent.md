---
kind: entry
status: open
title: The description says who will see the result, so the agent knows what it must relay
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: audience
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/Agent, SendMessage, AskUserQuestion; easel/chart
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `Agent`: "The agent's final report is not shown to the user — relay what matters." `chart`: "The person sees the chart, not this answer: tell them the headline number". `SendMessage`: "The recipient's human sees only the FIRST LINE as a one-line preview". `AskUserQuestion`: "The user may see only the question dialog".

**Pattern:** visibility stated per channel. The model cannot see the UI, so the tool tells it which part each reader gets.

**codescout:** partial. One audience is stated: Iron Law 6, "Subagents see only your brief" (`src/prompts/source.md#@iron-law-subagent-brief`). `src/prompts/README.md` rule 11 states the reverse fact, measured on 2026-11-24: "A request in tool output, which the agent meets after it has started the job, is read and not acted on." No codescout text says which part of a result the user sees.
