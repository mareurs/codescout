---
kind: entry
status: recorded
title: 'T-14: The ledger query that was never made: `artifact(find, kind="bug")` before editing a file'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-14
**Tool:** artifact
**Verdict:** wrong-tool
**Session:** 2026-08-06 — self-inflicted, during experiments to master merge preparation
**Summary:** The ledger query that was never made. The code seam was scouted properly (symbol bodies read, module tests run, real chunk output dumped — see [[2026-11-25-t-15-a-throwaway-printing-test-beat-reading-the-source-for:T-15]]) but the decision seam was not: no artifact(find, kind='bug') ran until roughly 60 tool calls later, and then only for an unrelated verify-open pass. Two open files were directly on point — docs/issues/2026-07-27-ast-chunker-no-minimum-chunk-size.md (open, high), whose Fix candidate 1 was verbatim the change then implemented at 250 chars, and which also carried a landing precondition (validate against the retrieval benchmark) and a sequencing decision, both violated; and docs/issues/archive/2026-07-28-audit-doc-refs-json-pointer-false-positive.md, whose root cause a newly-filed bug duplicated. Verdict recorded as 'wrong-tool (omitted call)'.
**Prompt gap:** The rule was in context from the first tool response — get_guide('project-activation-bootstrap') Phase 0 is auto-injected on workspace(activate) — but it is trigger-shaped by task category, and an agent that has classified its session as 'documentation + merge prep' answers 'am I doing bug work?' with no right up to the moment it edits a file with an open high-severity bug against it. Proposed fix: retrigger on file identity rather than task category — before the first edit to any file, query the ledger scoped to that path or subsystem. What the ledger holds (chosen-but-unimplemented fix candidates, landing preconditions, cross-change ordering) is unreachable from the code or git log. Filed as [[reconnaissance-patterns-archived-entries:R-55]] in docs/trackers/reconnaissance-patterns.md; narrative in F-2 of docs/trackers/release-promotion-session-log.md.

### T-14 — The ledger query that was never made: `artifact(find, kind="bug")` before editing a file

**Tool:** `artifact` · **Verdict:** wrong-tool (omitted call) · **Observed:** 2026-08-06,
self-inflicted, during `experiments` → `master` merge preparation.

The session opened with an uncommitted change in `src/embed/ast_chunker.rs`. The *code*
seam was scouted properly — symbol bodies read, module tests run, real chunk output
dumped ([[2026-11-25-t-15-a-throwaway-printing-test-beat-reading-the-source-for:T-15]]). The **decision** seam was never scouted. No
`artifact(find, kind="bug")` ran until roughly 60 tool calls later, and then only for an
unrelated verify-open pass.

**What the missing call would have returned.** Two open files, both directly on point:

- `docs/issues/2026-07-27-ast-chunker-no-minimum-chunk-size.md` (open, high) whose *Fix
  candidate 1* is, verbatim, *"Introduce `AST_CHUNK_MIN` (~200-300 chars) and coalesce
  consecutive inner declarations below it into one chunk, keeping the container header"*
  — the change that was then implemented at 250 chars. The same file carries a landing
  precondition (*"validated against the retrieval benchmark … must be measured, not
  assumed"*) and a sequencing decision (throughput work first, being vector-identical).
  Both were violated.
- `docs/issues/archive/2026-07-28-audit-doc-refs-json-pointer-false-positive.md`, whose root
  cause a newly-filed bug duplicated.

**Why the existing guidance did not fire — the transferable part.** The rule exists and
was *in context from the first tool response*: `get_guide("project-activation-bootstrap")`
is auto-injected on `workspace(activate)` and its Phase 0 says *"Bug or regression work:
`artifact(action="find", kind="bug", status="open")` — the known-bug ledger. Don't re-file
a filed bug as new."*

It is trigger-shaped by **task category**. An agent that has classified its session as
*documentation + merge prep* answers "am I doing bug work?" with no — and keeps answering
no right up to the moment it edits a file with an open high-severity bug against it. A
category trigger cannot fire for someone whose self-classification excludes the category.

**Prompt gap / proposed fix.** Retrigger on **file identity** rather than task category:
before the first edit to any file, query the ledger scoped to that path or subsystem. What
the ledger holds is unreachable by any other means — not from the code, not from `git log`:
chosen-but-unimplemented fix candidates, preconditions on landing, and cross-change
ordering decisions. Filed as [[reconnaissance-patterns-archived-entries:R-55]] (`miss → proposal`) in
`docs/trackers/reconnaissance-patterns.md`; narrative in F-2 of
`docs/trackers/archive/release-promotion-session-log.md`.

**Valid:** dated 2026-08-06
