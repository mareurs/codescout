---
kind: entry
status: blocked
title: 'CAP-19 step 1 falsifier: re-run the symbols cost recipe 30 days after the binary with the path text ships'
created: 2026-12-14
direction: box
entry_kind: residual
log:
- '2026-12-14 open created codescout:86d4386c-de67-42ca-938c-e821f3e04ba0'
- '2026-12-28 open -> blocked codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
revisit_by: 2027-01-13
source: docs/superpowers/specs/2026-12-14-symbols-states-what-its-path-costs-design.md
status_since: 2026-12-28
---

**What is open.** CAP-19 step 1 (commit `7e9ada94a`) puts the cost of a `symbols` name search in the `path` parameter: under 0.1 s on a file, under 1 s on a directory, 3 to 5 s with no path (medians of the builds that carry the directory-search fix `373adb062`). The text shipped on 2026-12-14 in the binary built from `e5e3295d0`. The clause "give the narrowest path you know" (review minor 6, `c4a87d708`) shipped the same day in the binary built from `4586a018c`, so the 30 days run from 2026-12-14 for both texts; the bounds did not change. Re-run the query on 2027-01-13 or later. Whether agents then choose a file path more often is not measured.

**What would close it.** 30 days after the release date, split the name searches of `symbols` in usage.db (client `claude-code`) by `codescout_sha`: a call counts when its sha descends from the release commit (`git merge-base --is-ancestor <release commit> <sha>`); classify the path as `tool-cost.py` does (docs/boxes/system/recipes/files/2026-12-13-what-does-each-codescout-tool-cost-in-time-and-in-context/; no extension means directory; globs left out). The recipe has no build filter, so it cannot do this split. The text stays if each median is inside its bound: file under 0.1 s, directory under 1 s, no path 3 to 5 s. Baseline, builds with the fix `373adb062` and before the text (2026-11-14 to 2026-12-14): file 128 calls p50 46 ms, directory 18 calls p50 341 ms, no path 37 calls p50 3158 ms; share of no-path name searches 37 of 183 (20.2%). A fall of that share is the wanted change.

**Blind spot.** The share moves for other reasons than this sentence (other fixes of the search speed, other work in the sessions), and the baseline has 18 and 37 calls, so the bounds are the safe side, not exact. A move from no path to a directory lowers the no-path share and raises the directory share; read both. The recipe cannot tell a cold from a warm language server.
