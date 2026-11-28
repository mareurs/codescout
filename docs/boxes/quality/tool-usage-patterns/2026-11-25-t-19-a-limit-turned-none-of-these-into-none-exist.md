---
kind: entry
status: recorded
title: 'T-19: A `limit` turned "none of these" into "none exist"'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-19
**Tool:** grep
**Verdict:** wrong-tool
**Summary:** grep(pattern='^id: ', glob='docs/**/*.md', limit=12) returned 'Showing 12 of 12 matches across 11 files'. All 12 were quoted or null, so the claim written — and committed — was that codescout's librarian guard 'covers docs/trackers/ and little else'. Counted without a limit: 50 files carry an unquoted 16-hex id:, the largest group being docs/issues/archive (27), ahead of docs/trackers (12). The glob was never at fault — the same glob with a narrower pattern found the tracker on the first try. The denominator was. This is [[2026-11-26-bl-2-grep-stop-printing-a-self-refuting-showing-n-of-n-when:BL-2]] seen producing a false claim in shipped prose. NOTE: no **Verdict:** line in the section.
**Prompt gap:** 'Showing N of N' is byte-identical to the string a complete result prints, so a capped sample is indistinguishable from an exhaustive one and there is nothing to notice. Caller-side habit, independent of any tool fix: any grep whose result will support a claim about *absence* must run without a limit — a limit converts 'none of these' into 'none exist'.

### T-19 — A `limit` turned "none of these" into "none exist"

`grep(pattern="^id: ", glob="docs/**/*.md", limit=12)` → *"Showing 12 of 12 matches
across 11 files."* All 12 quoted or `null`, so the claim written — and committed — was
that codescout's librarian guard "covers `docs/trackers/` and little else".

Counted without a limit: **50** files carry an unquoted 16-hex `id:`, the largest group
being `docs/issues/archive` (27), ahead of `docs/trackers` (12).

The glob was never at fault — the same glob with a narrower pattern found the tracker
on the first try. The denominator was. This is **[[2026-11-26-bl-2-grep-stop-printing-a-self-refuting-showing-n-of-n-when:BL-2]]** seen producing a false claim in
shipped prose, which is a different severity argument from the one it was filed on:
`Showing N of N` is byte-identical to the string a complete result prints, so a capped
sample is indistinguishable from an exhaustive one and there is nothing to notice.

**Caller-side habit, independent of the fix:** any grep whose result will support a
claim about *absence* must run without a limit. A limit converts "none of these" into
"none exist".
