---
kind: entry
status: inbox
title: box repoint apply on 30 skipped documents outlasts the 30 s tool timeout and stops half done
created: 2026-12-17
entry_kind: friction
log:
- '2026-12-17 inbox created codescout:post-release-d16'
severity: low
status_since: 2026-12-17
---

**What happened (measured 2026-11-25):** `codescout box repoint '<json>'` with `apply: true` and a `skip` list of 30 paths ran past the 30 s default of `run_command`. The call died after it had rewritten four of five documents. The second run (`timeout_secs: 300`) rewrote the fifth and printed `1 document(s), 1 citation(s)`; it is safe to repeat because a rewritten citation no longer matches.

**Expected:** the verb says in its help that it can take longer than 30 s on a repository with many documents, or it prints one progress line per document as it writes.

**Effect:** the session cannot tell from the dead call which documents changed; `git status` shows it.

## Now

Still real on 2026-12-17: `codescout box repoint --help` (text of `docs/boxes/scripts/repoint.py`) says nothing about duration or the 30 s tool timeout, and the catalog scan prints no progress; only the apply loop prints one `rewrote` line per document. A dry run with one move took 7.4 s. The slowness of `apply` itself was not re-measured.

**Promoted from:** [[2026-11-25-box-repoint-apply-on-30-skipped-documents-outlasts-the-30-s]]
