---
kind: entry
status: fixed
title: '`doc(update)` with a body on a file that has no frontmatter adds an `id` and `kind: unknown` block, and adds a blank line after the frontmatter of other files'
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'RESOLVED: the added block was a deliberate seed for empty files, not an adoption contract; the blank line is the render_body contract. Not run: a body patch on a rebuilt binary.'
---

**Summary:** A body patch through `codescout.doc.update` rewrites more than the body. A research data file with no frontmatter gained `---`, `id: '<hex>'`, `kind: unknown`, `---` and a blank line. Eleven plans and specs gained one blank line after their frontmatter.

**Symptom:** `git diff` of `docs/evals/data/2026-08-27-guide-injection/rubric-BRIEF.md` after one update showed `@@ -0,0 +1,5 @@` with the new block; ten files in all gained a frontmatter block, and `docs/superpowers/plans/2026-11-01-attribution-outcome-in-usage-db.md` gained a blank line at line 5.

**Reproduction:** HEAD `0c605e234`. A catalog document with no frontmatter that cites a moved bug. `codescout call doc` with `{"action":"update","id":"<its id>","patch":{"body":"<same body, one path changed>"}}`. Then `git diff -U0` on the file.

**Root cause:** Two parts. (1) `call` in `src/librarian/tools/update.rs` seeded a block of `id` and `kind` into every file with no frontmatter before any patch was read. The seed was written for a zero-byte leftover of a failed create, and it also reached a file that holds text. Measured by a test that failed with `---\nid: ...\nkind: spec\n---` around a plain file. (2) The blank line after the frontmatter comes from `render_body` (`src/librarian/frontmatter.rs`), which writes exactly one blank line there by design; it is not changed.

**Evidence:** Ten files with `@@ -0,0` hunks and twelve with more added than deleted lines, from `git diff --numstat` in one session on 2026-11-22; the files were restored with `git checkout` and edited directly.

**Fix:** The seed is written only for a file with no text, or when the patch sets a field (after the `closed` stamp, so a closing patch still gets its block). The `body` branch writes the body alone for a file with no block and a patch that sets no field. The blank line of part (2) stays: the contract of `render_body` is one blank line, and a file written without it gains one on its first body update.

**Tests added:** `a_body_patch_on_a_file_without_frontmatter_adds_no_frontmatter` and `a_body_patch_that_sets_a_field_on_a_file_without_frontmatter_writes_the_block` in `src/librarian/tools/update.rs`. A mutation that seeds for every file fails the first. The zero-byte case keeps its existing test. Two tests of `doc_ref.rs`, a file another session edits, failed once in the suite and passed alone and in the next run.

**Resume:** none for part (1). Part (2), the extra blank line on a file whose frontmatter had none, is the documented contract; change `render_body` only if that contract is to change.

## Fix provenance

- **SHA:** `6138d8e9e` (`experiments`)
- **patch-id:** `12bef3b777d83503aab9101b683bfeae088495b8`
