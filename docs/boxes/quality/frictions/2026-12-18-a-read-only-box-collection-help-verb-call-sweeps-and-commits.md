---
kind: entry
status: inbox
title: a read-only 'box <collection> help <verb>' call sweeps and commits another session's pending batched entry
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: ed4fc7b4-ee55-4681-b51b-c8fc01684e32
severity: low
status_since: 2026-12-18
tool: box
---

**What happened (2026-12-18):** `codescout box --project <codescout> quality/frictions help admit` printed the help and, on stderr, `sweep: committed 1 entries in quality/frictions: 991f25a` with the path of an entry another session had filed with `note` and not flushed (2026-12-18-box-close-status-is-missing-refusal-does-not-say-the-status). The commit carries that session's entry under a call that asked only for help.

**Why it matters:** `commit: batched` collections promise the writer commits at the end of its turn (`codescout box flush`). A help call is read-only by intent; a sweep from it commits a peer's half-finished work, and the peer's own flush then finds nothing.

**Suggested fix:** `help` (and every read verb) does not run the sweep; only write verbs and `flush` do. Or the sweep commits only entries whose session has ended.
