---
kind: entry
status: blocked
title: 'CAP-18 falsifier: re-run the re-read query 30 days after the binary with lines and checked ships'
created: 2026-12-14
direction: box
entry_kind: residual
log:
- '2026-12-14 open created codescout:86d4386c-de67-42ca-938c-e821f3e04ba0'
- '2026-12-28 open -> blocked codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
revisit_by: 2027-01-13
source: docs/superpowers/specs/2026-12-13-write-answer-lines-and-checked-design.md
status_since: 2026-12-28
---

**What is open.** CAP-18 shipped in code on 2026-12-14 (commits `ad8c94843` to `922259d92`): the answers of `create_file`, `edit_file` and `edit_code` carry `lines` and `checked`. Whether this cuts re-reads is not measured yet. The guide topic `write-answers` (commits `a4de87048`, `a1c1f5ed0`) delivers the meaning of both fields once per session. The binary that carries both was released on 2026-12-14 (`./scripts/rb.sh`; delivery checked: the first `edit_file` call of the session shipped the topic, the next one did not). The 30 days start on 2026-12-14, so run the query on 2027-01-13 or later. Count only calls of builds that carry the change.

**What would close it.** Run the same query as the spec, 30 days after the release: `.codescout/usage.db`, table `tool_calls`, client `claude-code`; a re-read is the next call of the same session, `read_file` or `symbols`, on the path just written by `create_file`, `edit_file` or `edit_code`. Compare with the baseline of 2026-12-13 (30 days):

| write | writes | re-reads | % |
|---|---:|---:|---:|
| `edit_code` | 5469 | 553 | 10.1 |
| `edit_file` | 16376 | 696 | 4.3 |
| `create_file` | 3175 | 29 | 0.9 |

Baseline total: 1278 re-reads, about 2.9 MB; 770 (60%) were followed by another write to the same file.

**Falsified if:** the share of re-reads that read the answered range does not fall, or a later read finds a file that differs from a write whose `checked` listed a check.

**Blind spot.** The query counts re-reads of the path only; it cannot tell a re-read that checks the write from one that prepares the next edit, except by the range read. Count only builds that carry the change: filter `called_at` by the release date.
