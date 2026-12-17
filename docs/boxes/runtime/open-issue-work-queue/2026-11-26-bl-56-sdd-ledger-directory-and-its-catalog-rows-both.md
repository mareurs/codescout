---
kind: entry
status: dropped
title: 'BL-56: SDD ledger directory and its catalog rows both vanished between sessions'
closed: 2026-12-17
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 zombie created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 zombie -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** BL-56
**Task:** SDD ledger directory and its catalog rows both vanished between sessions — gitignored catalog means unrecoverable, not stale
**Status:** zombie
**Status note:** **zombie 2026-08-30** — the disposition its own Resume prescribed. Hypotheses 4 and 6 acquitted from code + live measurement, plus a newly-found 9 (→ [[2026-11-26-bl-64-reindex-cli-carries-a-broken-copy-of-a-deliberately:BL-64]]) acquitted twice. Survivor is 8 (a foreign `codex` writer), and it is **unfalsifiable, not untested**: the catalog keeps no write audit trail, so "who deleted these rows" has no answer once the window closes. Re-open trigger in frontmatter
**Bug:** 73158c500ff6b293
**Phase:** 1

### BL-56 — SDD ledger directory and its catalog rows both vanished between sessions

**Status:** zombie 2026-08-30 — the disposition its own Resume prescribed. Hypotheses 4 and 6 acquitted from code plus live measurement, and a newly-found 9 (→ [[2026-11-26-bl-64-reindex-cli-carries-a-broken-copy-of-a-deliberately:BL-64]]) acquitted twice. The survivor is 8 (a foreign `codex` writer), and it is **unfalsifiable, not untested**: the catalog keeps no write audit trail, so "who deleted these rows" has no answer once the window closes. Re-open trigger is in the bug file's frontmatter.

**Valid:** dated 2026-08-29

`docs/boxes/quality/bugs/2026-11-22-sdd-ledger-directory-and-this-work-stream-s-catalog-rows.md`. Data-loss class. The catalog is
gitignored, so a vanished row is unrecoverable rather than merely stale — which is what makes a
root cause worth more than a re-create. Phase 1 on that basis alone.

**Worked 2026-08-30 — closed as `zombie`, which is what its own Resume asked for.**

There was no reproduction to run (*"the loss was noticed on resuming after a compaction,
with no session running to observe the deletion"*), so the work was to settle the named
hypotheses. Three of four are now closed:

- **6 (concurrent writers) — acquitted** by the file's own criterion. `journal_mode` is
  `wal` on the live catalog; `Catalog::open` sets `busy_timeout = 5000` at both sites,
  pinned by `open_sets_busy_timeout_for_cross_process_writers`; `append_entry` runs in one
  `IMMEDIATE` transaction; migrations use `BEGIN IMMEDIATE` explicitly for the
  two-instances case.
- **4 (`prune_missing` dead-root) — rejected from the code.** `derive_dead_roots` skips
  any path that exists, and the record's own Symptom says both files were still on disk.
  The guard fires before the dead-root climb starts.
- **9 (a `force` reindex DELETE) — new, and rejected twice.** Found while chasing 4;
  filed as **[[2026-11-26-bl-64-reindex-cli-carries-a-broken-copy-of-a-deliberately:BL-64]]**.

**The Resume's own step 2 was broken, and that is worth more than the acquittal.** It
prescribed reading `PRAGMA busy_timeout` from `sqlite3`. That pragma is per-connection,
so a fresh CLI connection reports its own default — measured `0`, against `5000` in the
code. Followed literally the recipe returns *"no timeout → largely convicts
concurrency"*, and no other answer was obtainable from it. A textbook member of
`docs/conventions/testing-discipline.md`.

**Why it closes as zombie rather than fixed.** The survivor — a foreign `codex` client
writing to the shared machine-local catalog — is not merely untested, it is
**unfalsifiable after the fact**: nothing records which process mutated a row. The
incident is undiagnosed because the evidence was never captured, not because the search
stopped early, and a recurrence would be exactly as opaque. If it recurs, propose a write
audit trail *first*; re-running the hypothesis list would repeat a search whose outcome is
already known.

### Closed

Swept 2026-12-17. The linked bug 2026-11-22-sdd-ledger-directory-and-this-work-stream-s-catalog-rows is wontfix, closed by the operator on 2026-12-13: a one-off event that has not recurred.
