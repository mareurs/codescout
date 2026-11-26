---
kind: entry
status: check-proposed
title: 'DC-5: A count of this class''s own instances is itself a member of it — "third time tonight" was false within the'
created: 2026-11-25
entry_kind: claim
log:
- '2026-11-25 check-proposed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** DC-5
**Actual:** Seven, under the unit stated in `detectable_by`, all on 2026-09-01. The fourth arrived roughly 40 minutes after the sentence claiming three.
**Asserted:** `c7be203f` commit message: "Third time tonight across two sessions." Also sent verbatim to the peer. The peer's reply then asserted "four, not three", which is also not seven.
**Automatable:** no
**Cost:** low
**Date:** 2026-09-01
**Decay kind:** measured-value-drift
**Detectable by:** NOT automatable, and that is the finding. A commit message is immutable, so there is nothing to repair; the population is open, so no query settles it. The remedy is at the write: never publish a bare tally of an OPEN class — state the unit and the derivation. Unit here: *a claim in a committed artifact, true when written, false after a later change, with nothing re-reading it, found 2026-09-01*. Under it: bug-file frontmatter `title:` at 15 after the H1 read 13; `cluster-promotion-session-log:F-1`'s status after `a2aedd49` wrote its correction; `OB-7`'s "fifteen tests" after the bug file moved to 13; `IC-3`'s `dyn Trait` blind-spot after `OB-7`'s probe refuted it; `OB-9`'s "and nothing does" after a peer did it; the peer's "the discrepancy is unresolved" after it was resolved; the peer's "All four were measured" after it added a fifth law.
**First written:** Written 2026-09-01 in `c7be203f`, true at that moment under any reading. Falsified within the hour by the peer's discovery of the CLAUDE.md instance, and by three more I had myself fixed in `42376ac2` and `c7be203f` and not counted.
**Found by:** incidental
**Magnitude:** Low cost, high illustrative value: the class has no fixed point. Any published count of its instances is a claim of exactly the kind it counts, so it decays by the same mechanism — and authoring the entry that documents it confers no protection. Two sessions published two different tallies within an hour, neither carrying its unit, neither reconcilable against the other without re-deriving both.
**Narrated in:** `OB-9` (near-miss numbers); `OB-1` § *Sub-pattern — resolve the referent from the artifact*; the peer's CLAUDE.md repair is `01791c67`
**Repair trigger:** none
**Site:** `c7be203f` commit message (immutable), and the general form — any tally of an open defect class published in a surface nothing re-reads
**Status:** check-proposed
**Surface:** commit-message
**Title:** A count of this class's own instances is itself a member of it — "third time tonight" was false within the hour

## DC-5 — A count of this class's own instances is itself a member of it — "third time tonight" was false within the hour

**Valid:** invariant

**Site:** `c7be203f`'s commit message — *"Third time tonight across two sessions"* — and the same
sentence sent to a peer. Immutable in both surfaces. The general form is any tally of an **open**
defect class published where nothing re-reads it.

**What decayed:** the number, within roughly forty minutes, by two independent routes. The peer
found a fourth instance in `CLAUDE.md` § *Testing Discipline* (`01791c67`); and three more were
already sitting in `42376ac2` and `c7be203f` — **my own fixes, from the same hour, uncounted by
the sentence counting them.**

**The derivation, since the whole entry is about not publishing a bare figure.** Unit: *a claim
in a committed artifact, true when written, false after a later change, with nothing re-reading
it, found 2026-09-01.*

| # | claim | invalidated by |
|---|---|---|
| 1 | bug-file frontmatter `title:` still "15" | the H1 corrected to 13 |
| 2 | `cluster-promotion-session-log:F-1` — *"correction not yet written to `OB-7`"* | `a2aedd49` writing it |
| 3 | `OB-7` — *"fifteen tests"* | the bug file's derivation moving to 13 |
| 4 | `IC-3` — `dyn Trait` named as the blind spot | `OB-7`'s dispatch-side probe refuting it |
| 5 | `OB-9` — *"and nothing does"* | a peer doing it, within the hour |
| 6 | peer's *"the discrepancy is unresolved"* (`7a2f14aa`) | the discrepancy being resolved (`fe085987`) |
| 7 | peer's *"All four were measured 2026-08-30"* | its own addition of a fifth law (`01791c67`) |

**Seven under that unit; I published three and the peer published four.** Neither figure carried
its unit, so the two are not reconcilable without re-deriving both — which is `CLAUDE.md`'s *"a
count of a defect population must arrive with its unit or not at all"*, arriving as a bill rather
than as advice.

**Why this is not repairable and what to do instead.** There is no fixed point. A count of this
class's instances is a claim of exactly the kind it counts, so it decays by the same mechanism,
and **authoring the entry that documents it confers no protection** — both tallies above were
written by parties actively writing about the class. A commit message cannot be amended after
the fact and an open population admits no settling query, so no `doctor` check is proposed here.
The remedy is at the write and it is one sentence: **for an open class, publish the unit and the
derivation, never the tally.** A dated derivation ages honestly; a bare number just becomes
wrong.

**Note on this row's own fields.** `found_by` is recorded as `incidental` because the schema's
enum has no `peer` value — the finding came from a cross-session exchange, which is now this
corpus's most productive discovery channel and is not expressible in the vocabulary. Small gap,
recorded rather than worked around silently. The schema did fire correctly on two invented
values in the first append attempt, which is the guard working.
