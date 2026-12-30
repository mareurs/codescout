---
kind: entry
status: inbox
title: run_command cuts a sed read of source to 30 lines, and the agent reads the same lines again
created: 2026-12-30
entry_kind: friction
log:
- '2026-12-30 inbox created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
severity: high
status_since: 2026-12-30
---

**Observed:** a `sed -n A,Bp file` whose answer passes the inline limit (about 9 kB) comes back as the first 20 and last 10 lines, at most 2,000 bytes (`HEAD_LINES`, `TAIL_LINES`, `GENERIC_FIELD_BYTE_BUDGET` in `src/tools/command_summary.rs`). `read_file` on the same lines gives a page of about 9 kB and the next call. So a read that is a little too long loses nearly all of its text.

**Measured** in the sessions of this repository, 2026-12-16 to 2026-12-30, range reads of source by `run_command`; "again" means the same lines in one of the next 6 calls:

| | Opus 5.6 | 5.5 models |
|---|---|---|
| range reads by shell | 2,559 | 593 |
| cut | 559 (22%) | 39 (7%) |
| cut, then the same lines read again | 270 of 559 (48%) | 23 of 39 |
| cut, then the buffer read | 94 of 559 | 12 of 39 |
| not cut, then the same lines read again | 29 of 2,000 (1.5%) | 14 of 554 |

On 5.6 the cut rate is 303 of 467 for reads of more than 200 lines and 256 of 2,092 for shorter ones: several ranges and a `grep` in one command share the one limit.

**Why it matters more on 5.6:** it reads source by shell in about 80% of the cases from the first read of a session, because it puts a `grep` and several `sed -n` in one call. That saves turns, and it is not a loss by itself. The loss is the cut.

**In a pilot** (Opus 5.6, no law 1, 12 runs, 5.54 USD, the instrument of [[codescout/prompt-hamsa/2026-12-30-a-78-does-iron-law-1-make-opus-5-6-read-by-symbols-on-edit]] with the tools loaded at the start or a first step in the shell): 17 shell reads, 10 cut, and all 10 were read again.

**Fix to try:** when every segment of the command only reads (`sed -n`, `cat`, `head`, `tail`, `grep`), show the first page up to the inline limit and name the lines that are left, as `read_file` does. Keep the short summary for builds and tests. Done when, on the same field count, "read again after a cut" falls well under 48%.

**Fix on the branch, 2026-12-30** (`1d8b035dd`, `496ffa7b0`, and the commit after `2165bc876`): a long output gets its first page and the `read_file` call for the rest when each part of the command reads, searches or is quiet, and each reader names source files only. An A/B run gave no verdict ([[codescout/prompt-hamsa/2026-12-30-a-79-does-a-first-page-in-place-of-30-lines-stop-opus-5-6]]: dead instrument). So this stays open until the field count, 14 days after the release. Count by the lines that were delivered: a read of the lines that did not fit is the normal next step, not a loss. About a fifth of the cut reads (138 of 731 by one estimate) stand beside another producer and keep the short summary.
