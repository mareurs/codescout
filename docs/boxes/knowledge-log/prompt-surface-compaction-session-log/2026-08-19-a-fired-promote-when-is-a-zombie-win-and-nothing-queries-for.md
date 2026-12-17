---
kind: entry
status: done
title: A fired `Promote-when` is a zombie win, and nothing queries for one
closed: 2026-12-17
created: 2026-08-19
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-7 — A fired `Promote-when` is a zombie win, and nothing queries for one

**Observed:** 2026-08-19, answering the operator's question *"is this a systemic failure?"*
after a seventh instance of [[W-4]]'s mechanism in two days.

**When:** Checking the *installation* surface rather than re-reading the error log — which
is what turned an impression into two verified gaps.

**Expected:** a validated entry whose promotion criterion has fired reaches the surface that
changes behaviour.

**Got — two gaps, both measured at the moment of the question:**

1. **[[knowledge-log-prompt-surface-compaction-session-log:W-4]]'s criterion fired and was never harvested.** It reads *"at 3, promote to
   `CLAUDE.md`"*; it had 4 datapoints and `Status: validated`. Probe across all three
   profiles: `grep -ci 'calibrat|instrument|measurement|sampl'` returned **0, 0, 0**. It had
   reached nothing, while the failure recurred three more times that evening.
2. **The one lesson that WAS promoted reached one profile of three.**
   `.claude/CLAUDE.md` was 115 lines and carried the Mutation-apply block;
   `.claude-sdd/CLAUDE.md` and `.claude-kat/CLAUDE.md` were 97 lines without it, and
   **byte-identical to each other** — so this was one un-propagated write, not gradual drift.

The second is the sharper one. **This session ran on `.claude-sdd`**, the profile missing
the block, and applied mutation discipline all evening only because codescout's
project-instructions path happens to resolve to `/home/marius/.claude/CLAUDE.md`, injecting
the other profile's copy as a second file. On a repo without that coincidence, the discipline
behind every verified result of this session is simply absent — and nothing would have said so.

**Probable cause:** fix-then-forget, which this project has already measured on two other
surfaces and not on this one. `get_guide("tracker-conventions")` records **39 of 57** entries
in one ledger with fired criteria unharvested over three months; CLAUDE.md's verify-open
cadence records a **75%** zombie-open rate for bug entries. Capture is excellent — session
logs, promote-when criteria, bug files, three `doctor` checks shipped today. Installation has
no gate at all: a criterion that fires emits no event, matches no query, and trips no CI
signal. `Status:` is the only field that would make it harvestable, and nothing reads it for
this purpose.

**Severity:** high — this is the mechanism by which every *other* lesson silently fails to
take effect, including the ones that would have caught the seven instances in [[knowledge-log-prompt-surface-compaction-session-log:W-4]]. A capture
system with no installation step converts effort into archaeology.

**Status:** mitigated — [[knowledge-log-prompt-surface-compaction-session-log:W-4]] promoted to all three profiles as *"Measurement — Never State a
Count Your Instrument Did Not Measure"*, the Mutation-apply block synced to the two that
lacked it, and all three files are now byte-identical (`md5 08f0ef6cb534`, 157 lines). The
general gap is unfixed: nothing stops the next fired criterion going the same way.

**Correction, same evening — the title overstates it, and the truth is worse.** Tracing where
the Mutation-apply rule came from turned up
`eduplanner-ui docs/trackers/archive/calendar-insight-panel-session-log-2026-08-18.md`, which
carries a **`Promotion status`** section: every `W-N` checked at archive time against the
target surface itself and marked *already promoted* (text quoted verbatim), *UNFIRED*, or
*FIRED but not yet applied*. Its `W-4` is logged as fired-and-unapplied with the exact text
to promote. **The audit exists and it worked.** "Nothing queries for one" was asserted
without checking the sibling repo — [[reconnaissance-patterns:R-3]]'s law, committed while filing a bug about unchecked
claims.

So the defect is narrower and more recursive: **the audit convention itself was never
promoted.** `promotion status` appears in **0 of 9** codescout session logs and **0 times**
in `docs/templates/session-log.md` — the generator they are all copied from, which does
mention `Promote-when` twice. Nine trackers collect criteria with no audit step because the
template never had one. That is [[W-5]] verbatim: fix the generator, the records were obeying
it.

And the failure that actually bit was not a missed firing. The audit caught the firing; the
*application* went to one profile of three, because the audit concluded "not found in the
user's global CLAUDE.md" — **singular** — and nothing re-checked. The remaining gap is
naming every instance of a multi-instance target, not detecting the fired state.

**Fix idea / Pointer:** the generator fix is **done** — `docs/templates/session-log.md` now
carries a `Promotion status` section and a `promotion-due` win status, so the fired state is
representable and queryable rather than only narratable. What remains is a `doctor` check for
fired-but-unharvested criteria, on the pattern
that worked three times today — `terminal_status_with_caveat` made a stated caveat queryable,
`archived_fix_sha_unresolvable` a broken anchor, `terminal_status_without_fix_anchor` a
missing one. Filed as `docs/issues/archive/2026-08-19-no-check-detects-a-fired-unharvested-promote-when.md`.
A profile-divergence check is the cheaper half and may not need `doctor` at all: three files
that should be byte-identical have an md5.

**Index row:** | F-7 | 2026-08-19 | high | process | mitigated | A fired `Promote-when` is a zombie win and nothing queries for one — W-4 sat unharvested for a day while its failure recurred 3×, and the one lesson that WAS promoted reached 1 of 3 profiles |

## Closed

Swept 2026-12-17 (D16). docs/templates/session-log.md has a Promotion status section (:104) and promotion-due (:237); the linked issue is fixed. The byte-identical copies in three profiles were not checked.
