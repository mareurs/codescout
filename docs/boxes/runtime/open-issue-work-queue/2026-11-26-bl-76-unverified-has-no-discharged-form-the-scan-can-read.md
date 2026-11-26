---
kind: entry
status: done
title: 'BL-76: `unverified:` has no discharged form the scan can read'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-76
**Next:** Two existing records could conform with a one-line edit if their authors want them silent: `Resolved by measurement …` (lowercase) and `Liveness caveat CLEARED …` (marker not leading). Neither is owed — unmarked behaviour is unchanged.
**Phase:** 1
**Status:** done
**Status note:** **done** 2026-09-12 — shipped as an ADDITIVE marker: a leading uppercase `CLEARED`/`REFUTED`/`RESOLVED`/`WITHDRAWN` silences the record and keeps its text; an unmarked caveat behaves exactly as before, which is what defuses the 2026-08-19 objection. `MEASURED` is deliberately excluded — the one record using it is an ESCALATION. Verified live: 2 silenced, 3 negative controls still reporting; both test halves observed RED under mutation
**Task:** Give `unverified:` a DISCHARGED form the scan can read, so a settled doubt keeps its text and stops firing. Five authors already invented in-band markers (`CLEARED`, `REFUTED`, `Resolved by measurement`) that `terminal_status_with_caveat` cannot see, because it keys on presence alone

### BL-76 — `unverified:` has no discharged form the scan can read

**SCOUTED 2026-09-12, not implemented — and the scout is the deliverable, because this was
already decided once.** `scan_terminal_status_with_caveat`'s doc comment records the same proposal
being declined on 2026-08-19, as `CAP-7`'s open decision 2, and declined *explicitly* rather than
by omission:

> Reports every caveat, with no severity split — `CAP-7`'s open decision 2 asked whether to
> distinguish blocking from informational caveats via a leading marker. **Not done, and not
> deferred silently: no such marker convention exists**, so introducing one now would leave every
> caveat written before today unmarked and force them all into whichever bucket the default picks.
> That is a worse report than an undifferentiated one.

`CAP-7` itself reads **COMPLETE**, *"there is nothing left to design"*, so this is a settled
decision and not an unfinished one. Two things about it have changed, and both are worth recording
whether or not the decision is revisited.

**Its premise is now false.** *"No such marker convention exists"* was true when written. It is not
true today: `BL-75` pass 2 found **five** records whose `unverified:` opens with an in-band marker
— `CLEARED <date>`, `REFUTED <date>`, `Resolved by measurement`, and one escalation — written
independently by different authors with no convention to follow. A de facto grammar emerged in the
field precisely because the field has two machine states and its writers need three.

**Its objection is defused by construction, and cheaply.** The stated cost was that every
pre-existing caveat would be forced into whichever bucket the default picks. That only holds if the
default changes. Make **absence of a marker mean exactly today's behaviour — reported** — and no
existing caveat moves bucket, by definition. The change becomes strictly additive: a record that
wants to say *settled* gains a way to, and every record that says nothing keeps its current
reading.

**Recommendation: do NOT implement, and the reason is value rather than difficulty.** The check is
report-only and gates nothing — its own comment says the cost of an over-broad list is *"a line in
a scan nobody is gated on"*. Against that, a marker convention has to land on four served surfaces
that must not disagree (`CLAUDE.md`, `docs/TAXONOMY.md`, `docs/issues/_TEMPLATE.md`,
`src/prompts/guides/tracker-conventions.md`) plus the scan and its tests. Spending a
four-surface convention change to correct a number nobody is gated on is poor value, and
**`BL-75` already banked most of the benefit** by recording that the count partly measures the
missing state — a reader who knows that will not misread the number, which is what the marker
would have bought.

**What would change the recommendation:** the check becoming gating, or the in-band markers
spreading far enough that `doctor`'s output is mostly settled doubts. Both are observable, and the
second is the one to watch — re-derive it, do not assume it has held.

**SHIPPED 2026-09-12 — the recommendation was OVERRULED and one of its two premises was wrong.**
Re-measured before building: `unverified:` is documented on **two** surfaces, not four —
`src/prompts/guides/tracker-conventions.md` and `docs/issues/_TEMPLATE.md`. `CLAUDE.md`,
`docs/TAXONOMY.md` and `.codescout/system-prompt.md` carry **zero** mentions, so `CAP-7`'s *"landed
across four surfaces"* is itself stale. The cost argument above overstated the blast radius by
double, which is worth leaving on the record rather than quietly correcting: a recommendation
resting on an unre-derived count is the thing this ledger exists to catch.

**The design ratifies the corpus's own convention.** A leading, uppercase `CLEARED` / `REFUTED` /
`RESOLVED` / `WITHDRAWN` marks the doubt settled; the scan skips the record and the sentence saying
what was doubted survives. An unmarked caveat is reported exactly as before, so no pre-existing
record changes bucket — that is the whole answer to the 2026-08-19 objection, and it makes the
change strictly additive.

**Leading and uppercase are both load-bearing**, for the reason `librarian::statements` anchors
`**Valid:**` at column 0: prose and field share a vocabulary, so *"resolved the crash by widening
the lock"* must not read as a discharge. **And `MEASURED` is deliberately not a marker** — the one
record opening `MEASURED … AND WORSE THAN THIS RECORD FIRST STATED` is an ESCALATION, and a rule
keyed on *"the caveat was revisited"* would have silenced the single record in the population that
got worse.

**Verified against the live corpus with the rebuilt CLI, not only fixtures:** the two
leading-uppercase records went silent, and three negative controls kept reporting — the escalation,
a lowercase `Resolved by measurement …`, and a `Liveness caveat CLEARED …` whose marker is not
first. **The headline count is NOT cited as evidence**: peers committed three `docs/issues/`
commits between the two readings, so 120 → 119 is confounded by a corpus that moved, and the
per-record check is the sound one.

**Both test halves were observed RED under mutation** (`caveat_is_discharged` forced to `true`),
not merely written: the absence assertion is monotone under a matcher that accepts everything, so
its control — an ordinary caveat that must *still* report — is what makes it worth anything.
