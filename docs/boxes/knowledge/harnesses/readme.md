---
kind: collection
title: Harness research
commit: new-entries
entry_kinds:
- finding
- benchmark
- harness
- question
fields:
  harnesses:
    type: list
  benchmark:
    type: scalar
  source:
    type: scalar
  retrieved:
    type: scalar
  evidence:
    type: enum
    values:
    - primary
    - secondary
    - anecdote
hot_cap: 12
initial_status: live
key_style: dated
lifetime: ledger
stale_after: 90d
statuses:
  live: open
  answered: terminal
  superseded: terminal
  retracted: terminal
template: harness-research-template
template_version: 1
---

# Harness research

Research notes about other coding-agent harnesses: Claude Code, Codex CLI, OpenCode, Aider, Cursor, Gemini CLI, OpenHands, Droid, Goose and the rest. One entry per finding. Scope: harnesses only. A codescout tool friction goes to `quality/frictions`; a codescout eval of our own goes to `quality/probes`.

## What goes in an entry

- `benchmark`: one public benchmark or leaderboard that ranks harness and model pairs. Say what it measures, its task count, its URL, and who submits the scores.
- `finding`: one measured claim, such as a score, a same-model delta between two harnesses, or a cost. Give the number, the model, the harness and the date of the number.
- `harness`: one harness, and how it is built: its tools, its search, its context strategy. Say only what a source shows.
- `question`: what we do not know yet, and what source would answer it.

## Evidence rules

- Each number names its source URL in the `source` field and the date you read it in `retrieved`.
- `evidence` is `primary` (the leaderboard page, the paper, the vendor's own post), `secondary` (a report about it) or `anecdote` (a blog or a forum post with no method).
- A self-reported leaderboard score says so in the body.
- Benchmark numbers decay. Write `**Valid:** dated YYYY-MM-DD` with the date of the number.
- A newer number for the same cell supersedes the old entry: `codescout box harnesses supersede <old>`.

## How an entry ends

- `answered`: a `question` that an entry now answers. Cite it with `[[key]]`.
- `superseded`: a newer entry replaces it.
- `retracted`: the claim was wrong. Say why in one line.

## Entry template

**Claim:** <one or two lines>

**Numbers:** <the table or the values, with model, harness and date>

**Caveats:** <self-reported, contamination, cost not reported, saturation>

**For codescout:** <what it teaches us, or "nothing yet">
