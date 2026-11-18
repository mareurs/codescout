# A-002 — An incremental index build gives no sense of how much work is left

- **Kind:** friction
- **Severity:** low
- **Surface:** `index(action="build")` / `index(action="status")`
- **Date:** 2026-11-16
- **Build:** afac1bb72

**Did:** switched the checkout from an older branch to `experiments-albert` (status reported
`behind_commits: 662`), then `index(action="build")` (default, not `force`), then
`index(action="status")` twice, about 1 and 9 minutes later.

**Expected:** some measure of remaining work for a catch-up build: files queued vs done, or at
least the number of changed files the build found.

**Got:** both polls returned `"indexing": {"status": "running", "done": 0, "total": 0,
"eta_secs": null}`. Between the polls `chunk_count` went from 114,898 to 117,458 and
`file_count` from 3,656 to 3,665, so the build was progressing. The `note` explains the
initial build (chunk_count climbs from 0) and the force re-embed (chunk_count stays stable),
but not the incremental catch-up that is the most common case after a pull or branch switch.
There the count moves by only a small amount and has no known end point.

**Repro:** 1/1. Any checkout whose index is behind HEAD by many commits; run a default build and
poll status.

**Evidence:** status responses kept locally in `raw/`.

**Cost:** the user asked "does the whole index have to be rebuilt?" and "how long will it take?";
neither could be answered from the tool output.

**Known?** Partly. `docs/issues/archive/2026-06-15-index-status-zero-progress-during-healthy-build.md`
(fixed) added the note for the initial build; the incremental case is not covered.

**Idea:** at build start, report the number of files whose hash changed (the build already
computes it) as `total`, or add one line to the note for the incremental case: "chunk_count
moves by the changed files only; there is no total".
