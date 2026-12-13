---
kind: entry
status: open
title: A costly codescout tool states its cost next to its benefit, from measured numbers
created: 2026-12-13
entry_kind: idea
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
source: operator, 2026-12-13, from context-engineering/claude-patterns
status_since: 2026-12-13
when: next
---

**Valid:** dated 2026-12-13

**Rests on:** [[2026-12-13-a-costly-tool-states-its-cost-next-to-its-benefit-and-leaves]] (the Claude pattern, marked by the operator on 2026-12-13). Claude Code's `Agent`, `PushNotification` and `CronCreate` state a cost beside the benefit and leave the call to judgment.

## Idea

A codescout tool whose call is slow or large states that cost in its description, next to what the call buys, as a measured number. The agent then weighs the call; it is not told never to make it.

## What exists today

Checked 2026-12-13 at `experiments`:

- One guide weighs cost against benefit with a threshold: `src/prompts/guides/scribe.md:3`.
- No codescout tool schema read on 2026-12-13 states a cost.
- Costs are measured but not told to the agent: [[2026-12-08-references-119-of-469-claude-code-calls-in-30d-took-10-s-or]] counts 119 of 469 `references` calls in 30 days at 10 s or more.

## What is missing

- The list of costly calls, measured from usage.db (wall time and output size per tool and mode).
- A one-line cost in the description of each, and a way to keep the number current.

## Costs

- IRON LAW 4, token economy: a line in every `tools/list` for each costly tool.
- A stated number goes stale when the tool gets faster.

## What would show it wrong

Agents avoid a costly call where it was the right one, or the stated cost drifts from the measurement.
