---
kind: entry
status: fixed
title: An incremental index build gives no sense of how much work is left
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: friction
severity: low
status_since: 2026-11-17
surface: index(action=build) and index(action=status)
---

Source: Albert's batch `albert-feedback-2026-11-part1`, finding A-002, reported 2026-11-16.

**Did:** Switched the checkout from an older branch to `experiments-albert` (status reported `behind_commits: 662`). Then ran `index(action="build")` (default, not `force`), and `index(action="status")` twice, about 1 and 9 minutes later.

**Expected:** Some measure of remaining work for a catch-up build: files queued versus done, or at least the number of changed files the build found.

**Got:** Both polls returned `"indexing": {"status": "running", "done": 0, "total": 0, "eta_secs": null}`. Between the polls `chunk_count` went from 114,898 to 117,458 and `file_count` from 3,656 to 3,665, so the build was progressing. The `note` explains the initial build (chunk_count climbs from 0) and the force re-embed (chunk_count stays stable), but not the incremental catch-up that is the most common case after a pull or branch switch. There the count moves by only a small amount and has no known end point.

**Repro:** 1/1. Any checkout whose index is behind HEAD by many commits: run a default build and poll status.

**Evidence:** Albert kept the status responses locally (not filed).

**Cost:** The user asked "does the whole index have to be rebuilt?" and "how long will it take?". Neither could be answered from the tool output.

**Known?** Partly. `docs/issues/archive/2026-06-15-index-status-zero-progress-during-healthy-build.md` (fixed) added the note for the initial build. The incremental case is not covered.

**Fixed:** 2026-11-17 at `7440c020f` (patch-id `ac3bd64058a2`). The status note now covers the incremental catch-up. A real `total` is not done. Issue: `docs/issues/archive/2026-11-17-index-status-note-omits-the-incremental-build-case.md`.

**Idea:** At build start, report the number of files whose hash changed (the build already computes it) as `total`. Or add one line to the note for the incremental case: "chunk_count moves by the changed files only; there is no total".
