---
kind: entry
status: done
title: 'SRI-13: Audit volume prerequisites for SRI-7'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-13
**Task:** Audit volume prerequisites for [[codex-pilot-checks-2026-10-13:T-7]] — empty-diff suppression, payload clamp, health bytes
**Status:** done
**Notes:** DONE 2026-09-01, 40ab56f6 (patch-id d3021d83634be0f6b8d7c69200f241f80f9e5f96). Measured first: 27,505/27,914 rows (98.5%) were empty {} diffs, and 23 augmentation rows held 88% of payload bytes. Verified live: a reindex went from ~2,750 commits-update rows to 0 empty diffs (20 rows total, all real). Closed 3 bug files. [[codex-pilot-checks-2026-10-13:T-7]] was unshippable on the old population — 380k rows/day into a committed file.

## SRI-13 — Audit volume prerequisites for SRI-7

**Valid:** dated 2026-09-01

**Why it exists:** scoping [[2026-11-25-sri-7-committed-audit-shards-phase-2-of-sri-1:SRI-7]] started by histogramming the live trail instead of reading
the spec's Phase 2 bullets, and the histogram said the spec's volume analysis was aimed at
the wrong term. The spec proposed filtering "pure reindex churn" at export; reindex churn is
**0.4%** of the rows. The dominant terms were two defects nobody had measured.

**Measured** (live catalog, 1.74-hour window, 27,914 rows):

| class | rows | share | payload chars | share |
|---|---:|---:|---:|---:|
| `commits` update, payload `{}` | 27,505 | 98.5% | 55,010 | 6% |
| `artifact_augmentation` update | 23 | 0.08% | 786,771 | **88%** |
| `artifact` update, churn keys only | 107 | 0.4% | 25,359 | 3% |
| genuine signal | 279 | 1.0% | ~22k | 3% |

Unfiltered that is ~380k rows/day into a git-committed file. [[2026-11-25-sri-7-committed-audit-shards-phase-2-of-sri-1:SRI-7]] was not shippable on it.

**Shipped** at `40ab56f6` (patch-id `d3021d83634be0f6b8d7c69200f241f80f9e5f96`): a `WHEN`
guard on the UPDATE triggers (`IS NOT`, never `<>`); a stand-in for oversized values in
UPDATE diffs only, leaving DELETE images verbatim because that is where the forensic value
is and not where the bytes are; and `payload_bytes` + `largest_payload_bytes` on
`audit::health`.

**Verified live, not just in tests.** Triggers are schema-level, so the fix reached the
still-running old-binary server the moment an upgraded process opened the catalog. A reindex
that previously wrote ~2,750 `commits`/`update` rows wrote **20 rows, 0 empty diffs**. A real
tracker append wrote **441 chars** where it would have written 7,364.

**Closed three bug files:** the empty-diff one (opened on notice during this measurement),
the augmentation-params one (its "measure first" step discharged by the table above), and the
writer-abort one — whose BLOB half got a test born red on the real production error, and
whose NULL-key half is closed by narrowing the module-doc invariant rather than by a guard
no caller can reach.
