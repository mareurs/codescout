---
kind: entry
status: done
title: Reading the source artifact's own limits sections before designing overturned my headline and re-pointed the target
closed: 2026-08-27
created: 2026-08-27
entry_kind: win
status_since: 2026-08-27
archived: 2026-12-01
---

## W-22 — Reading the source artifact's own limits sections before designing overturned my headline and re-pointed the target

**Observed:** 2026-08-27, `/reconnaissance` invoked after a breadth-first sweep of
the `get_guide` surface and before any design work on it.

**Pattern:** When a report is *about* an artifact, read that artifact's own
evidence-and-limits sections before leading with your own measurement — in
particular any section whose **heading** claims to correct, contextualise, or bound
the class of measurement you are about to present. Heading text is a near-free
filter: *"…and it corrects both anecdotes"* and *"What this census is NOT"* are
direct warnings, readable without fetching the body.

**Counterfactual:** Without this pass, the design would have opened on *"63% of the
corpus delivered per session"* as its motivating number. Concretely:

- That figure is a **top-24% tail draw** (median is 2 topics/session, n=91), and
  the source artifact pre-labels the move as the error its own headline made.
- It points at the wrong target. "The corpus" is not the cost centre; the
  **bundle** is — `tracker-conventions` + `librarian` = 54,878 B, co-occurring in
  38 of 91 sessions, **74.4%** of every guide byte ever auto-delivered here, and
  they arrive by *different* calls, so targeting either alone leaves the other
  arriving whole.
- It hides the inverse finding entirely: **three topics have never auto-injected
  in 91 sessions** — `iron-laws-detail`, `librarian-runtime`, `untrusted-content`,
  26,329 B, 25% of the corpus. A corpus-wide framing cannot see a quarter of the
  corpus that costs nothing because it is never delivered.
- It would have left direction (b) looking viable. The census supplies the
  already-run experiment: `librarian-runtime` was hand-split out of `librarian.md`
  *specifically to keep the parent lean*, and in 91 sessions **nothing has ever
  followed that edge** — the parent's 20 KB is intact and 9,774 B became
  unreachable.

**Confirming data points:**
1. [[knowledge-log-prompt-surface-measurement-session-log:F-30]] (this session) — the anecdote-as-headline miss this scout caught.
2. Three code claims the scout **confirmed**, which would otherwise have shipped
   on inference: `GetGuide::force_inline() → true` (`src/tools/guide.rs:119-124`,
   read — so a 34 KB guide is never buffered); the injection path has **no byte
   budget** (positive control: the same grep finds five budget constants in
   `src/tools/core/types.rs`, and `guide_block` at 805-820 calls none of them);
   and `Symbols::relevant_guide_topic` branches `overflow`/`output_id` →
   `progressive-disclosure`, else → `symbol-navigation`.
3. One measurement the scout produced that is **absent** from the bug file and
   survives its correction: the corpus is growing fast behind the largest trigger.
   `tracker-conventions` went **10,377 → 34,333 B in ten days** (`git show
   'experiments@{2026-08-17}:…'`, corroborated independently by
   `src/librarian/adapter.rs:197`'s contemporaneous *"10.4 KB + 19.9 KB"*
   comment); corpus-wide 75,441 → 104,827 B, **+39%** since the [[2026-11-26-bl-25-the-byte-cap-evicts-rules-into-get-guide-topics:BL-25]] measurement
   of 2026-08-16. The census makes this sharper rather than softer: the file that
   tripled is 46.5% of all bytes ever delivered.

**Impact:** med — prevented a design anchored on a tail statistic, and re-pointed
it from "the corpus" to a two-file bundle plus a growth rate.

**Promote-when:** A second instance of a report leading with a measurement its own
source artifact had already classified as unrepresentative. At 2 datapoints,
promote to the reconnaissance skill's Phase 1 as: *"When the seam is a document,
read its limits-and-corrections sections before quoting your own figure on its
subject — headings advertise them."* Route as craft-shaped: it holds in any repo
and needs no codescout dialect.

**Status:** validated — single datapoint, caught before any design work. Awaiting
promotion criterion.

**Valid:** dated 2026-08-27

Claims 2 and 3 re-verify at the bytes; claim 1 is this session's own record.

**Rests on:** [[knowledge-log-prompt-surface-measurement-session-log:F-30]], same session — this win is [[knowledge-log-prompt-surface-measurement-session-log:F-30]]'s counterfactual, not
independent evidence of the pattern.

**Index row:** | W-22 | Reading the source artifact's own limits sections before designing overturned my headline and re-pointed the target | validated |
