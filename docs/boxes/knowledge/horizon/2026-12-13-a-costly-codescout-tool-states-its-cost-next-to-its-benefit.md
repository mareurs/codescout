---
kind: entry
status: promoted
title: A costly codescout tool states its cost next to its benefit, from measured numbers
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

**Rests on:** [[2026-12-13-a-costly-tool-states-its-cost-next-to-its-benefit-and-leaves]] (the Claude pattern, marked by the operator on 2026-12-13). Claude Code's `Agent`, `PushNotification` and `CronCreate` state a cost beside the benefit and leave the call to judgment.

## Idea

A codescout tool whose call is slow or large states that cost in its description, next to what the call buys, as a measured number. The agent then weighs the call; it is not told never to make it.

## What exists today

Checked 2026-12-13 at `experiments`:

- One guide weighs cost against benefit with a threshold: `src/prompts/guides/scribe.md:3`.
- No codescout tool schema read on 2026-12-13 states a cost.
- Costs are measured but not told to the agent: [[2026-12-08-references-119-of-469-claude-code-calls-in-30d-took-10-s-or]] counts 119 of 469 `references` calls in 30 days at 10 s or more.

## Measurement, 2026-12-13

`.codescout/usage.db` read-only, rows with `client_name = 'claude-code'` (real sessions; the `timing`, `door` and probe clients left out), `called_at` in the 30 days before the newest row, `2026-11-13 11:03:14.592` to `2026-12-13 11:03:14.592`: 192942 rows. `latency_ms` excludes the write-lock wait and MCP transport. `output_bytes` is the text the caller received, so a buffered result counts as its envelope. Tools with fewer than 30 calls are left out.

Positive control: `references`, `claude-code`, `latency_ms >= 10000`, before 2026-12-04 gives 113 of 445 (25.4%). [[2026-12-08-references-119-of-469-claude-code-calls-in-30d-took-10-s-or]] gave 119 of 469 (25.4%) on a window 4 days longer, which the 30-day retention has since swept.

| tool | n | p50 ms | p90 ms | p99 ms | >= 10 s | output p50 B | output p90 B | buffered |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| references | 499 | 1882 | 20024 | 45008 | 24.6% | 656 | 2953 | 0.8% |
| librarian | 75 | 720 | 11916 | 242398 | 16.0% | 2774 | 6606 | 36.0% |
| symbols | 12784 | 33 | 2040 | 9732 | 0.8% | 2587 | 6349 | 13.9% |
| search_by_description | 36 | 721 | 1595 | 2809 | 0% | 6168 | 9897 | 16.7% |
| get_guide | 177 | 5 | 20 | 346 | 0% | 5398 | 27570 | 0% |
| workspace | 957 | 122 | 362 | 1493 | 0.1% | 4685 | 12012 | 0.7% |
| grep | 30181 | 21 | 262 | 1182 | 0% | 1540 | 5116 | 5.9% |
| read_file | 41672 | 2 | 11 | 208 | 0% | 3747 | 9372 | 0% |
| run_command | 77611 | 132 | 63841 | 264198 | 14.3% | 843 | 4300 | 7.6% |

Read: by time, `references` is the one costly call with enough rows; `librarian` is slow in its tail but has 75 rows. By context, `get_guide` sends the largest answers (p90 27570 bytes), then `workspace` and `search_by_description`. `run_command` time is the command's own (builds, tests), not a cost the tool can state. Not measured: whether a stated cost changes what agents call.

### Per mode

Same window and client, modes read from `input_json`; groups with fewer than 10 rows (5 for `get_guide` and `librarian`) left out.

| tool, mode | n | p50 ms | p90 ms | >= 10 s | output p50 B | output p90 B |
|---|---:|---:|---:|---:|---:|---:|
| `symbols` name search, body | 8781 | 31 | 2078 | 0.8% | 2105 | 6088 |
| `symbols` overview (path only) | 3242 | 32 | 1888 | 0.5% | 3275 | 6951 |
| `symbols` name search, no body | 692 | 81 | 8448 | 3.3% | 1056 | 4177 |
| `librarian` `reindex` | 14 | 11073 | 84468 | 64.3% | 6530 | 8480 |
| `librarian` `audit_doc_refs` | 14 | 280 | 20445 | 21.4% | 1790 | 4033 |
| `librarian` `doctor` | 24 | 734 | 7973 | 0% | 932 | 6742 |
| `get_guide` `librarian` | 30 | 4 | 8 | 0% | 27570 | 29917 |
| `get_guide` `iron-laws-detail` | 24 | 6 | 10 | 0% | 20111 | 21860 |
| `get_guide` `progressive-disclosure` | 10 | 3 | 13 | 0% | 17237 | 17629 |
| `get_guide` `tracker-conventions` | 17 | 3 | 7 | 0% | 16569 | 18260 |
| `workspace` `status` | 51 | 501 | 810 | 0% | 13575 | 21268 |
| `workspace` `activate` | 748 | 126 | 265 | 0% | 4801 | 8654 |
| `references` first call of a session | 108 | 2474 | 22253 | 22.2% | 904 | 4342 |
| `references` later call | 391 | 1762 | 18390 | 25.3% | 620 | 2152 |

Read: the time cost sits in `librarian reindex` (14 rows), `references` and a `symbols` name search without a body; why that mode is slower than one with a body is not measured. The context cost sits in four `get_guide` topics of 16 to 28 KB and in `workspace status`. The first `references` call of a session is not slower than the later ones; the first call is a proxy for a cold language server, not its measured state.

## What is missing

- Which axis each description names: time (`references`, `librarian reindex`, a `symbols` name search without a body) or context bytes (the large `get_guide` topics, `workspace status`). A cold and a warm language server are not told apart in usage.db, so that split needs another instrument.
- A one-line cost in the description of each, and a way to keep the number current.

## Costs

- IRON LAW 4, token economy: a line in every `tools/list` for each costly tool.
- A stated number goes stale when the tool gets faster.

## What would show it wrong

Agents avoid a costly call where it was the right one, or the stated cost drifts from the measurement.

## Closed

**Promoted to:** docs/trackers/capability-proposals.md, CAP-19
