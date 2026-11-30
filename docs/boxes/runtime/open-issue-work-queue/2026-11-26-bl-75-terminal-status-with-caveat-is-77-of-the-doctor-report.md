---
kind: entry
status: done
title: 'BL-75: `terminal_status_with_caveat` is 77% of the doctor report and has never been swept'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-75
**Next:** Nothing owed on this row. The one actionable residual is now its own bug ([[2026-09-12-append-entry-drops-section-and-index-row-on-the-params-path]] (old id in the fenced block below), `IC-15`) carrying a refuse-vs-honour decision; the other two are blocked on `IC-17`'s owner field and on Claude Code sending no `progressToken`.
**Phase:** 3
**Status:** done
**Status note:** **done** 2026-09-12 — both passes plus a verification pass over the actionable bucket. Live and archived records triaged; `unverified:` has two machine states and needs three, so the count is partly an artifact of a missing discharged marker. Verifying the still-live bucket against CODE flipped one of four — the loudest — to correctly-parked: a deliberate design decision reads exactly like an unfixed gap in its author's own words
**Task:** Triage `terminal_status_with_caveat`: a bug record that is terminal but carries an `unverified:` caveat is unreachable by the canonical triage query, so live residual work sits in files that read as closed

### BL-75 — `terminal_status_with_caveat` is 77% of the doctor report and has never been swept

Measured 2026-09-12: `librarian(action="doctor")` returns 155 violations, of which **120** are
`terminal_status_with_caveat` — every other check combined accounts for 35. **Re-derive that split
rather than citing it**; it is a count of a moving population and two of this session's numbers
already drifted between readings.

The check fires on a bug record whose `status` is terminal (`fixed` / `mitigated` / `wontfix`) while
an `unverified:` field is still set. Its own finding text states the cost: such a record *"cannot be
reached by the canonical triage query"*, so whatever the caveat says is still unproven sits in a
file that reads as closed to every query this project runs. Two sampled instances carry real
residual work — one records *"Directions 2 and 3 of the Fix are STILL OPEN"*, invisible because the
record is both `fixed` and archived.

**The check offers two discharges and the finding text names both** — discharge the caveat and clear
the field, or leave both, in which case the record stays honest and findable. So this is not a
sweep-to-zero: some fraction of the 120 is correctly parked, and a pass that drives the number down
is the wrong shape. The deliverable is a triage that separates *discharged*, *still live*, and
*correctly parked*, with the last two staying exactly as they are.

**PASS 1 DONE 2026-09-12 — the 14 LIVE records triaged; the 106 archived are not started.** The
population re-derived to the same figure across two runs, and splits **106 archived / 14 live**.
The live ones are the sharp end: a record that is terminal, caveated **and** still in `docs/issues/`
reads as closed to the triage query while sitting in the directory reserved for open work.

**Still live — residual work the caveat names and no query can reach (4).** These are the finding's
real cost, and none is a documentation problem:

- `docs/issues/2026-09-10-the-shrink-guard-covers-three-prose-write-paths-and-misses-the-two-that-lose-code.md`
  — *"Advisory only — `edit_code(action=replace)` WARNS and does not refuse, so a caller who ignores
  the warning still loses the code."* Data-loss shaped, and the loudest of the four.
- `docs/issues/2026-09-02-the-concurrent-activation-guard-substitutes-proximity-for-identity.md` —
  *"Only the FALSE-POSITIVE half is fixed"*, with the root-cause section naming a second and worse
  consequence of the same gap.
- `docs/issues/2026-09-02-append-entry-two-call-protocol-manufactures-a-capture-window.md` — the
  window is closed only for callers who pass the new parameters, and they are opt-in.
- `docs/issues/2026-09-03-a-held-write-lock-names-no-owner-progress-or-duration.md` — two of three
  prescribed remedies shipped at `d1b6146d`; the third did not.

**Correctly parked (6).** Each names a gap its author reasoned about and declined, mostly *"no
regression test"* where `scripts/` has no harness to hang one on, plus two that are explicitly
unclosable — one whose residual *"is NOT closed and cannot be"* because nothing binds an ack's sid
list to what the operator was told, and one whose bisect *"remains INFEASIBLE: the rate is too low
to separate signal from noise"*. **These must stay exactly as they are.** The check's own finding
text endorses it: *"leave both: the record stays honest AND findable, which is the whole point of
the field."*

**Unverified diagnosis (4).** The fix works and the root cause is inferred rather than confirmed —
a wine job's `ppid==0` requirement never re-verified against CI, a VDI's missing VC++ install
inferred from `vswhere` alone, a CrowdStrike rule name unobtainable without console access, and a
pathspec non-scoping measured by target enumeration rather than by observing a real cross-session
rewrite. Cheap to discharge only where the instrument is reachable, which for three of the four it
is not.

**So the number must not be driven down, and that is the finding.** Of 14, six are correctly parked
by their own reasoning and three more are blocked on instruments this machine does not have. A pass
that closes `terminal_status_with_caveat` to zero would be deleting honest caveats to satisfy a
check built to surface them — the check counts *records carrying an unproven claim*, which is a
healthy number to have, not a backlog. What it cannot do is distinguish the four above from the
ten, and that separation is the only deliverable here.

**PASS 2 DONE 2026-09-12 — the archived records triaged, and the finding is a missing STATE, not a
backlog.** Population re-derived and stable across three runs at the split recorded in pass 1.
Classified by what each caveat claims about itself, reading the full `unverified:` frontmatter
rather than `doctor`'s `detail`, which truncates — and truncation is exactly where a residual-work
clause hides.

| bucket | disposition |
|---|---|
| parked-deliberate | largest bucket — the author declined it in writing; leave |
| unverified-here | fix works, verification blocked on an instrument this host lacks |
| no-regression-test | `scripts/` has no harness, so nothing can gate several of these |
| still-live | residual work with no disposition marker — the actionable set |
| discharged-or-refuted | the caveat's own text reports the question answered |

**Read those as a NARROWING, not a verdict.** The classifier is regex over prose and left roughly
one in five unbucketed; the residue was read by eye and contained actionable records the rules
missed, which is the honest measure of the instrument. Re-derive rather than citing these bands.
The first attempt was worse — it left more than half unclassified because it lacked the rule that
decides most of them: **a disposition marker outranks a residual-work marker.** *"Two residues,
both deliberate: Fix step 3 is still ABSENT"* describes outstanding work that its author declined,
and bucketing it as live would manufacture a task nobody owes.

**The structural finding: `unverified:` has two machine-readable states and its authors need
three.** A doubt can be open, or settled, or never raised — and the field can only be present or
absent. `terminal_status_with_caveat` keys on presence, so a settled doubt keeps firing, and the
only way to silence it is to delete the sentence recording what was doubted and how it was
resolved. **Five records show authors refusing that trade and inventing an in-band marker instead**,
each independently: caveats that open `CLEARED <date>`, `REFUTED <date>, both by measurement`,
`Resolved by measurement, not by a fix from this session`, and one — `MEASURED <date> AND WORSE
THAN THIS RECORD FIRST STATED` — that is an *escalation* rather than a discharge. The field is
being used as a mutable log of the doubt's life; the check reads only whether it exists.

That is `IC-6`: a namespace with no way to say *answered* except by destroying the evidence. It
also means the headline count is **partly an artifact of the missing state** rather than a measure
of unproven claims, so tracking the number over time measures the wrong thing until a discharged
marker exists.

**Nothing was discharged here, and that is a decision rather than an omission.** The check's own
remedy text sanctions both options — *"Either discharge it and clear the field, or leave both: the
record stays honest AND findable"* — and the authors who wrote `CLEARED` into the field chose the
second deliberately. Clearing it for them would delete the record to satisfy a check built to
surface it, which is pass 1's finding applied to the cases that look most clearable. One candidate
was rejected on its own terms: a caveat asking a reader to *"confirm the real check also reports 1
rather than 5"* now reads **0**, because the corpus moved — consistent with the fix and not the
confirmation that was requested, so it stays.

**Follow-up worth its own row, not done here:** give the field a discharged form the scan can read
— a leading token, or a sibling key — so a settled doubt keeps its text and stops firing. That is
the only change that makes this count mean what readers already assume it means.

**VERIFICATION PASS 2026-09-12 — the actionable bucket checked against CODE, and one of four
flipped.** Both passes above classify by what each caveat says about itself. A caveat is a
**self-report**, and a self-report cannot distinguish *"unfixed gap"* from *"deliberate choice"* —
an author writes both in the same words. So the still-live bucket was re-read against the
implementation rather than the prose.

- **Mis-bucketed — the shrink-guard record, and it was the one called loudest.** Its caveat reads
  *"Advisory only — `edit_code(action=replace)` WARNS and does not refuse, so a caller who ignores
  the warning still loses the code"*, which is true and reads like an unfixed data-loss gap. The
  call site says otherwise: *"It warns rather than refuses, and there is deliberately no `force` to
  escape: a refactor that legitimately collapses a long function into a short one is byte-identical
  to the defect, so refusing would block the first in order to catch the second."* **Correctly
  parked**, and its `create_file` half was separately resolved as a deliberate exemption.
- **Confirmed live — the concurrent-activation guard.** The warning rides the response of the call
  that *performed* the switch, so it reaches the switcher while the harmed party is whoever
  resolves against the wrong workspace afterwards. An alarm delivered to the wrong observer.
- **Confirmed live — the `append_entry` two-call window, and this ledger's own maintenance is an
  instance.** Adding the rows above took `append_entry` (params) and then a separate body write,
  leaving each entry row-less in between. Not avoidable: `index_row` is bound to the
  section-writing path, so a params-backed ledger has no single-call form, and the allocator's own
  comment states the bound — *"a caller doing two calls always leaves the entry row-less for the
  interval between them, and no discipline available to them shortens it."*
- **Confirmed live — the held-write-lock record.** Two of three prescribed remedies shipped; the
  progress surface did not.

**The record had also MOVED under the triage.** The shrink-guard file was renamed between pass 1
and this check, so a citation written hours earlier was already dead. Re-resolve a bug path at use
rather than carrying one across a pass.

**So read the buckets above as a narrowing and verify any row before acting on it.** Three of four
survived; the one that did not was the one whose prose was most alarming. The failure mode is
precise: a deliberate design decision, written up honestly by its author as a limitation, is
indistinguishable from an outstanding defect at the level of the sentence.

**RESIDUALS DISPOSED 2026-09-12 — every one now has a verdict, and only one was ever mine to
fix.** Each of the three survivors was taken to its own `## Resume`, and two name a blocker rather
than a task:

- **Activation guard — BLOCKED, and the workarounds are forbidden in writing.** Its Resume reads
  *"Do not tune the 5s window or add a `ReturnToHome` exemption — both trade one wrong answer for
  another. This unblocks when `IC-17` gets its owner field."* The defect is that a warning rides
  the response of the call that *performed* the switch, so it reaches the switcher and not the
  party harmed; delivering it correctly needs an owner to deliver it to, which is `IC-17`'s field.
  Nothing to do here that is not explicitly ruled out.
- **Write-lock progress — BLOCKED ON THE CLIENT, and the mechanism already ships.** Bullet 2 asks
  for progress on long-running writes. `2026-09-05-librarian-tools-cannot-emit-progress-…`
  measured the ceiling: **Claude Code sends no `_meta` on `CallToolRequest`, so there is no
  `progressToken` and `ctx.progress` is always `None` for this client.** The code is correct and a
  client that requests progress gets it; implementing bullet 2 here would emit nothing. This is
  worth stating precisely because *"not shipped"* and *"ships and is inert"* read identically in a
  caveat.
- **`append_entry` two-call window — ACTIONABLE, and scouting it surfaced a second defect.**
  Direction (3) — *let `append_entry` write the section and the row in one file write* — already
  shipped, **for the prose path only**. On the params path the same five fields
  (`title`/`body`/`anchor_heading`/`index_row`/`index_after_line`) are declared, parsed and never
  read, because the section is built inside the `entry_collection.is_none()` branch. Filed as
  `docs/issues/2026-09-12-append-entry-drops-section-and-index-row-on-the-params-path.md`
  (`IC-15`), which carries the refuse-vs-honour decision. **That is the whole remaining work of
  this row**, and it is a code change to a shared write path rather than a tracker edit.

**So "fix the residuals" resolved to one fix, two blockers and one new bug** — and the two
blockers only became visible by reading each record's `## Resume` rather than its caveat. A caveat
says what is unproven; the Resume says whether anyone can act, and those are different sentences
written at different times.

**Id that the text above mentions as dead:**

```
e311751dbff4bb9d
```
