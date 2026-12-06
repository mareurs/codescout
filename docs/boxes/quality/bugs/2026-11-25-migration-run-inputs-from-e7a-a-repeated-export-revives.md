---
kind: entry
status: wontfix
title: 'Migration-run inputs from E7a: a repeated export revives facts and a second plan misreads 237 written citations'
anchors:
- src/cli/cutover.rs sha256:12efa54424660a7ff2c9d2d8d6f6b2c0068d901b32f7ef0ca1d8d1fb08391dcc
closed: 2026-12-06
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-06 open -> wontfix codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-06
---

## Summary
Inputs that the plan for the real migration run (about 70 repositories, E8) must handle. They come from the E7a dry runs; the numbers are in `docs/research/data/2026-11-24-e7a-cutover-dry-run.txt`. E7a leaves `codescout cutover export` correct for one run on a clean tree and does not make a second run safe.

## Symptom
1. A repeated `export` can revive facts. After a first `export` and a manual edit, a second `export` rewrites from the old catalog again (final review, Important 4 of E7a). Not reproduced as a test.
2. After `export` and a commit, a second `plan` reports 237 more `unrecoverable` citations. The E7a review checked them one by one, by file and line: each is a canonical `[[slug:TOKEN]]` form that `export` itself wrote. `plan` writes nothing for them; the count is inflated.
3. In the scratch clone, the fixed point holds: `moved = 0` in every class after `export` and a commit.
4. The plan must also decide: 121 params entries whose id is not a token, and 66 renames (both counts from the data file above).

## Root cause
(1) and (2) are read from the code and the data file, not from a failing test. `plan` classifies a citation by the old catalog's ids, so it does not know a canonical form that an earlier `export` wrote.

## Fix
Not done. The plan for the migration run must either make `export` refuse or skip what a previous run wrote, or make `plan` recognise the canonical `[[slug:TOKEN]]` form.

## Resume
Write the migration-run plan after E7e. Reproduce (1) on a scratch clone first: `export`, edit a fact, `export` again, diff.

unverified: an earlier review said an argument of `rewrite_block` at `src/librarian/cutover/plan.rs:619` is dead (it is passed `&now`); not re-read after the fix rounds. Check it before removing anything.

## Closed

The migration run is done (O2, 2026-12-05) and `cutover plan` and `cutover export` are deleted on branch e8-6 (`d61a68179`), so no second export or plan can run.
