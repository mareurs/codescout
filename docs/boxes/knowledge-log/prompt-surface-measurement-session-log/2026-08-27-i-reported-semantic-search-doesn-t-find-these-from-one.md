---
kind: entry
status: done
title: I reported "semantic search doesn't find these" from one filtered query, with no control
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-41 — I reported "semantic search doesn't find these" from one filtered query, with no control

**Valid:** dated 2026-08-27

**Observed:** 2026-08-27, verifying that the three repos' new trackers were discoverable.

**Got:** I ran one query — `find(kind="tracker", semantic="<paraphrase>", limit=8)` — got
eight unrelated trackers, and reported to the user that *"semantic ranking doesn't find
these… they're indexed and embedded; they just don't rank."* I offered it as a limitation
I could not fix.

**It was wrong, and one control refuted it.** The same query **unfiltered** returns the two
genuinely-best artifacts at #1 and #3. They are `kind: bug`; my `kind="tracker"` filter
excluded them, and `semantic_find` backfilled the page with the nearest surviving trackers
(`src/librarian/catalog/find.rs:255-276` — the loop widens `k` until the page is *full*,
not until the results are *close*). A verbatim-title query with the same filter returns the
target at #1, proving filter and ranking both work.

**Why it got past me:** the response carries no score and no starvation hint, so a starved
page is byte-identical in shape to a satisfied one. But the response's silence is only half
of it — the other half is that I ran a filtered query and no control, which is the same
omission as [[knowledge-log-prompt-surface-measurement-session-log:F-38]] (selection never validated) and the same shape [[knowledge-log-prompt-surface-measurement-session-log:W-26]] names: *a comparison
establishes that two groups differ, never which knob names the group.* I had written [[knowledge-log-prompt-surface-measurement-session-log:W-26]]
ninety minutes earlier.

**Third datapoint for [[knowledge-log-prompt-surface-measurement-session-log:W-26]], and the sharpest**, because here the wrong conclusion was not
about a third-party system — it was my own report to the user, delivered with a hedge
("I didn't want to report it as solved") that made it read as careful rather than
unverified. Confidence-hedging is not a substitute for a control.

**Severity:** med — one wrong claim published to the user, self-caught within the same
session when the user asked for proof. Nothing was built on it.

**Fix:** the real defect is filed as `docs/issues/archive/2026-08-27-semantic-find-fills-the-page-past-relevance-with-no-score.md`
(`4b257f3be10ec322`) with a one-call reproduction. **FIXED 2026-08-27 in `e4569fcc`**
(patch-id `4008d77b`): responses now carry a per-item `distance` and a `semantic_starved`
hint, so a starved page is no longer byte-identical to a satisfied one. The behavioural
half still stands
workarounds there: never conclude "nothing is indexed about X" from a single *filtered*
semantic query — drop the filter and re-run before believing it.

**Status:** fixed-verified — claim retracted to the user in-session; bug filed with proof
and a reproduction that was re-run after filing and reproduced byte-identically.

**Index row:** | F-41 | I reported "semantic search doesn't find these" from one filtered query, with no control — the unfiltered control refuted it | fixed-verified |
