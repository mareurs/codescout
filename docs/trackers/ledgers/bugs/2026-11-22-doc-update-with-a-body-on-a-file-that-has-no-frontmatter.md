---
kind: entry
status: open
title: '`doc(update)` with a body on a file that has no frontmatter adds an `id` and `kind: unknown` block, and adds a blank line after the frontmatter of other files'
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'Not established: whether the added block is meant (the update adopts the file) or a side effect; whether the extra blank line comes from the door or from the rewrite of the body.'
---

**Summary:** A body patch through `codescout.doc.update` rewrites more than the body. A research data file with no frontmatter gained `---`, `id: '<hex>'`, `kind: unknown`, `---` and a blank line. Eleven plans and specs gained one blank line after their frontmatter.

**Symptom:** `git diff` of `docs/evals/data/2026-08-27-guide-injection/rubric-BRIEF.md` after one update showed `@@ -0,0 +1,5 @@` with the new block; ten files in all gained a frontmatter block, and `docs/superpowers/plans/2026-11-01-attribution-outcome-in-usage-db.md` gained a blank line at line 5.

**Reproduction:** HEAD `0c605e234`. A catalog document with no frontmatter that cites a moved bug. `codescout call doc` with `{"action":"update","id":"<its id>","patch":{"body":"<same body, one path changed>"}}`. Then `git diff -U0` on the file.

**Root cause:** Not read. The `repoint` verb now reports a file with no frontmatter instead of sending it to the door, so no caller of this verb hits it.

**Evidence:** Ten files with `@@ -0,0` hunks and twelve with more added than deleted lines, from `git diff --numstat` in one session on 2026-11-22; the files were restored with `git checkout` and edited directly.

**Fix:** None.

**Tests added:** None; `tests/test_box_root_repoint.py` pins only the verb's side.

**Resume:** Read the update path for a body patch (`src/librarian/tools/update.rs`) and decide whether adopting a frontmatter-less file is the contract.
