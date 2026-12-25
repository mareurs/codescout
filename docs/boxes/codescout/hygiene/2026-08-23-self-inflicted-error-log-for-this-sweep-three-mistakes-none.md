---
kind: entry
status: done
title: 'Self-inflicted-error log for this sweep: three mistakes, none caught by the write tools themselves, all caught by re-running the verifier'
closed: 2026-12-25
created: 2026-08-23
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-19 — Self-inflicted-error log for this sweep: three mistakes, none caught by the write tools themselves, all caught by re-running the verifier

**Valid:** dated 2026-08-23

**Type:** miss (process) · **Observed:** 2026-08-23, this sweep.

Three distinct authoring errors this session, kept together because they share one lesson: the
write tools returned "ok" / `updated: true` for all three, and only a subsequent, independent
`doctor` or `find` re-check surfaced the problem.

1. **A file dropped from a 20-item parallel `edit_markdown` batch.** Fixing the "missing
   `kind:`" class ([[codescout-hygiene:HY-16]]) required 21 edits; only 20 were fired, `docs/trackers/archive/
   tracker-redesign-session-log.md` was simply left out of the tool-call list by transcription
   error. All 20 calls returned `"ok"`. Caught by an explicit post-batch verification pass
   (`awk` over frontmatter for all 21 target files), not by anything in the write path. Initially
   mis-attributed to the session's own [[todo-tool-misbehaviors:BUG-021]] (parallel-write partial-apply) warning, which had
   just fired on the same batch for an unrelated reason — worth naming because the *plausible*
   explanation and the *actual* one were different, and only checking distinguished them.
2. **A `Valid:` insertion anchored on a table-row fragment, corrupting the table.** [[reconnaissance-patterns:R-95]]'s
   `entry_cited_from_outside_but_undeclared` fix used an `old_string` that was a substring of a
   markdown table cell, not the whole cell — the anchor didn't include the row's closing ` |`.
   The edit succeeded; the result was a `**Valid:**` line injected *inside* the table, with the
   row's closing pipe now dangling on its own line below it. Caught by the very next `doctor`
   run's `validity_unparseable` check (new finding, unrelated to what it was originally added
   for) — not by any table-structure awareness in `edit_markdown` itself, which has none.
3. **A bug omitted from a sub-agent's write-approval instructions despite the sub-agent already
   having the answer.** The fix-SHA investigation fork found and reported a 6th resolvable file
   (`2026-08-19-archived-fix-shas-orphan-when-experiments-rebases.md`, SHA `c757cbb4`) in its
   findings table, but the follow-up message approving writes only listed 5 — a transcription
   drop on the coordinating side, not the fork's. The fork correctly did exactly what it was
   asked (5 fixes, not 6); the gap was invisible until a fresh `doctor` scan still showed 7
   `terminal_status_without_fix_anchor` findings against an expected 1.

**Common shape.** In all three, "the tool said ok" and "the intended state exists" came apart,
and nothing about the write path itself signaled the gap — only re-deriving the expected state
independently (a fresh `find`, a fresh `doctor`, a line count) and diffing against it did.
Directly on point for the project's own "Conclude Last" and "run the reproduction" discipline:
the tempting move after a clean "ok" is to move on; the corrective move is to verify against an
independent source before concluding a batch finished cleanly.

**Kin:** the project bug file `docs/issues/archive/2026-03-21-parallel-edit-file-partial-state.md`
([[todo-tool-misbehaviors:BUG-021]], cited during item 1); this session's overall pattern of re-running `doctor` after every
batch, which is what caught all three.

## Closed

a log of three mistakes of one session, all repaired in it
