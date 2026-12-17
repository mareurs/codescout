---
kind: entry
status: in-force
title: Five API drops stranded uncommitted subagent work; incremental commits and one-line tasks are the fix
created: 2026-12-17
entry_kind: reference
log:
- '2026-12-17 new created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 new -> in-force codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
revisit_by: 2027-03-17
status_since: 2026-12-17
---

## F-9 — Five API drops stranded uncommitted subagent work; incremental commits and one-line tasks are the fix

**Valid:** dated 2026-08-24

**Observed:** 2026-08-24, five separate agent terminations during the hidden-info fixture
rounds — four `API Error: Connection lost mid-response` / `The response stopped arriving`,
and one process exit when Claude Code itself restarted.

**When:** long-running implementer or reviewer subagents on large diffs, especially once a
subagent's context passes ~200k tokens.

**Got, per occurrence:**

| # | died at | stranded |
|---|---|---|
| 1 | ~10 min in | 887 insertions in `gen_fixture.py`, uncommitted |
| 2 | mid-sentence, "the restored assertion is nearly vacuous" | 1,413 insertions across two files |
| 3 | immediately, before any tool call | nothing |
| 4 | one line after "21 passed. Committing" | the commit itself |
| 5 | CC process exit | `null_control.py` (17 KB) + test changes |

**Probable cause:** long responses. Every drop landed mid-response; the immediate one (#3)
was the only exception and cost nothing.

**Workarounds, both validated in this session:**

1. **Instruct implementers to commit whatever is green as soon as it is green.** Added after
   drop #2; drop #4 then cost only a commit instead of an hour.
2. **When only a commit remains, send a one-line instruction.** The reply is then too short
   to drop. Used to recover #4 — the agent came back with a single SHA and subject line.
3. **Recover by inspection, not by restart.** In every case `git status` plus a test run
   established what survived; the work was intact each time and resuming beat re-dispatching.
   For #5 the remaining task was self-contained, so a *fresh* agent was cheaper than resuming
   one carrying 421k tokens of history.

**Severity:** med — no work was ultimately lost, but roughly two hours of subagent time was
re-spent before the workarounds were in place, and each recovery cost a controller
verification round.

**Status:** mitigated

**Fix idea / Pointer:** carry "commit incrementally" in every implementer dispatch brief as
standing text rather than adding it after the first drop.

**Index row:** | F-9 | Five API drops stranded uncommitted subagent work | mitigated |

**Promoted from:** [[2026-08-24-five-api-drops-stranded-uncommitted-subagent-work]]
