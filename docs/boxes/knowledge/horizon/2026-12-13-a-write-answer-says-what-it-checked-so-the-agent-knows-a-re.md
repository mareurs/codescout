---
kind: entry
status: promoted
title: A write answer says what it checked, so the agent knows a re-read adds nothing
closed: 2026-12-13
created: 2026-12-13
entry_kind: idea
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
source: operator, 2026-12-13, from context-engineering/claude-patterns
status_since: 2026-12-13
when: next
---

**Valid:** dated 2026-12-13

**Rests on:** [[2026-12-13-does-a-do-not-re-check-what-the-harness-guarantees-rule-fit]] (the Claude pattern, marked by the operator on 2026-12-13). Claude Code's `Read` says "Do NOT re-read a file you just edited to verify — Edit/Write would have errored if the change failed".

## Idea

Each codescout write answer names what it checked and what it did not, in one short field. When the field says the write was checked, a re-read gives the agent nothing new, and the answer can say so. The repository's law is ALWAYS VERIFY: the answer is the verification, stated, not a request for trust.

## What exists today

Checked 2026-12-13 at `experiments`:

- `edit_code` re-parses the file after a write, rolls back a replace that lost symbols or broke the syntax, and sets `corruption_check: "skipped"` when it could not check (`src/tools/symbol/edit_code.rs:452`).
- `create_file` and `edit_file` answer `{"status":"ok","wrote_to":…,"rel_path":…}` (seen in this session's calls): nothing says what was checked.

## What is missing

- One field, the same on every write, for what was checked (bytes on disk equal the bytes sent; the syntax parses; the symbols kept) and what was not.
- A guide line that a re-read after a write whose field says checked is not needed.

## Costs

- IRON LAW 4, token economy: a few bytes on every write answer.
- It must state facts, not reassurance: a field that says checked when nothing was checked would teach agents to skip a needed read.

## What would show it wrong

Agents re-read as often with the field as without it. Or a later read differs from a write whose field said checked.

## Closed

**Promoted to:** docs/trackers/capability-proposals.md, CAP-18
