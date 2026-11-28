---
kind: entry
status: done
title: 'SRI-7: Committed audit shards (phase 2 of SRI-1)'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-7
**Task:** Committed audit shards — export WAL to per-host JSONL in git (phase 2 of [[codex-pilot-checks-2026-10-13:T-1]])
**Status:** done
**Notes:** Shipped 2026-09-02, merged to experiments at bbee621c (16 commits, fast-forward). Per-(host,month) JSONL shards, merge=union, repo-scoped export keyed on git_root. Task 4's review found a Critical the design shared with its own fixture: export selected rows with NO repo predicate behind a single global watermark, while the catalog is machine-wide (54,304 rows across 8 repos, 3 of them client work) — so the first reindex in any repo would drain the machine's backlog into it. Nothing leaked; no shard file was ever written. Fixed as Task 6: per-repo watermark, git_root destination, rows attributed through the artifact they hang off, unattributable rows reported and left unexported so they stay recoverable. Prereq T-13 (volume) landed first: reindex churn 2,750 rows -> 20, a tracker append 7,364 chars -> 441. Final review's blocker was the three cursor writes being un-transactional, so a crash between them could permanently strand a gap — now one transaction, gaps persisted first, with the ordering marked load-bearing at the site. 20 rulings, 5 wrong-or-incomplete (25%), every one caught by a review or an implementer; recorded in sdd-ruling-log.md.

## SRI-7 — Committed audit shards (phase 2 of SRI-1)

**Why:** the audit WAL ([[2026-11-25-sri-1-catalog-append-only-audit-trail-wal-of-mutations:SRI-1]]) is machine-local like everything else in the catalog — the same liability class it exists to make forensic. Exported to committed per-host JSONL shards, one machine can answer "which session on the other machine deleted these rows".

**Shape:** `audit_log export` → `.codescout/audit/<host>-<YYYYMM>.jsonl`, append-only, `merge=union` gitattribute (different hosts write different files; same-host branch merges union cleanly — global order derives from `(host, seq, at_ms)`, never line position). Watermark `audit_exported_through_seq` + doctor's unexported-delta report keep the replica honest: a committed log must never read as complete when it is only as fresh as its last export ([[ic-13-capped-result-presented-as-complete:IC-13]]). Export folds into `reindex`/`merge_worktree` so it cannot be forgotten ([[ic-3-declared-not-wired:IC-3]]); reindex churn filtered from export by default. Precedent: augmentation sidecar (`f565504a`).

**Acceptance:** a row mutated on host A is queryable on host B after pull; same-host two-branch shard merge needs no manual resolution; doctor names the unexported delta; a merged read labels each host's coverage window.

**Depends on:** [[2026-11-25-sri-1-catalog-append-only-audit-trail-wal-of-mutations:SRI-1]] (row format designed export-ready there: `seq` monotone/never-reused, watermark key reserved). Full design: `docs/superpowers/specs/2026-09-01-catalog-audit-trail-design.md` § Phase 2.

**Unblocked 2026-09-01 by [[2026-11-25-sri-13-audit-volume-prerequisites-for-sri-7:SRI-13]].** Three design decisions settled before planning, two of
them correcting the spec's Phase 2 sketch:

- **Read path: merge-on-query, stateless.** `audit_log` reads the local table and streams the
  shard files, merging on `(at_ms, host, seq)`. No import step and no second copy — an
  imported replica is the exact shape [[2026-11-25-sri-6-two-representations-one-truth-seams:SRI-6]] exists to remove, and shard filenames encode
  `host` + `YYYYMM` so `since`/`until` prunes files before opening them.
- **Shard scope: everything except `commits`-table rows.** The `commits` table is a cache of
  git, so committing an audit of it into git is circular; at ~192 rows/day it is also the
  largest remaining term. Still audited locally, just not exported.
- **Prerequisites first ([[2026-11-25-sri-13-audit-volume-prerequisites-for-sri-7:SRI-13]]), not folded in.** The two volume defects are logically
  independent of an export feature, and fixing them first made the *local* trail usable
  immediately rather than holding that behind SRI-7 shipping.

Steady-state estimate after [[2026-11-25-sri-13-audit-volume-prerequisites-for-sri-7:SRI-13]], grounded on the catalog's own 98-day history (3,545 events
≈ 36/day, 4,446 artifacts): roughly **1–2 MB/month/host**. The 1.74-hour window this was
scoped in was a burst — an SDD run with 9 commits, several reindexes and a merge — and must
not be extrapolated as a rate.
