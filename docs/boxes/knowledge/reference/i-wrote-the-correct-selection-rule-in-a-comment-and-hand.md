---
kind: entry
status: in-force
title: I wrote the correct selection RULE in a comment and hand-enumerated one of the two files it selects — re-armed within 10 hours, by a peer, on the gate carrying my own prediction that this would happen
created: 2026-12-17
entry_kind: reference
log:
- '2026-12-17 new created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 new -> in-force codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
revisit_by: 2027-03-17
status_since: 2026-12-17
---

## F-10 — I wrote the correct selection RULE in a comment and hand-enumerated one of the two files it selects — re-armed within 10 hours, by a peer, on the gate carrying my own prediction that this would happen

**Valid:** dated 2026-09-03

**Severity:** med
**Category:** self-friction
**Status:** mitigated — a peer widened the list; nothing yet DERIVES it

**Observed.** `3e8193a0` (2026-09-03, ~10:00) extended
`reader_docs_contain_no_retired_call_forms` with the `.codescout` root and
`docs/issues/_TEMPLATE.md`. The justification is a comment I wrote directly above the
entry: a template is *"prescriptive, copied verbatim into every new bug file, so a stale
call form in it propagates itself once per bug."*

By ~20:00 the same day a peer had found three more files the list missed —
`docs/ROADMAP.md`, `docs/TEAM-ONBOARDING.md`, and **`docs/templates/session-log.md`** —
filed and archived
`docs/issues/archive/2026-09-03-two-file-templates-propagate-retired-call-forms-into-new-files.md`,
and extended `FILES` with the note *"missed the first time this gate was written."*

**The defect is not the missing file; it is the missing file sitting beside a correct rule
that selects it.** *"Prescriptive, copied verbatim"* is true of `docs/templates/session-log.md`
in exactly the sense it is true of `docs/issues/_TEMPLATE.md` — the same predicate, the same
propagation mechanism, one copied per session log instead of one per bug file. I stated the
selection rule and then hand-enumerated one member of the set it defines. Nothing in the
gate derives the list from the rule, so the rule's correctness bought nothing.

**And the same commit predicted this, in writing, and it changed nothing.** `IC-14`'s member
7, authored in `3e8193a0`, says: *"The fix is not a wider list — that re-arms on the next
axis."* It re-armed within ten hours, on the very gate that carried the sentence, found by
someone else. Knowing the class did not prevent the instance — which is `CLAUDE.md` §
*Observer Blindness*'s own measured claim ("every one was committed by an author actively
writing about that class") holding for a fourth time, and the reason that section says to
build a mechanism rather than resolve to check harder.

**Cost.** No failed call and no wrong code: the peer's extension is additive and all three
guards stay green. What it cost is a second party's time to re-derive a population I had
already characterised correctly, plus one bug file and one commit that would not have
existed had the list been derived.

**What would actually fix it, and why I did not do it here.** The gate's population should
be computed, not typed: every tracked `.md` whose path matches a template/prescriptive
predicate, plus every root, minus a small documented exclusion list — so adding a template
enrolls it automatically. That is a different change from this bug's, needs its own red, and
would want the exclusion list to be the thing under review rather than the inclusion list.
Filed here rather than done, because doing it inside a fix for something else is how the
inclusion list got hand-typed in the first place.

**Rests on:** `3e8193a0` (patch-id `a6584765c1e76bfaea7b2697eb991b4e63571c2e`); the peer's
uncommitted extension to `src/prompts/mod.rs` read at 2026-09-03; `IC-14` member 7 in
`docs/trackers/issue-clusters/IC-14-guard-narrower-than-its-name.md`.

**Index row:** | F-10 | 2026-09-03 | med | self-friction | mitigated | I wrote the correct selection RULE in a comment and hand-enumerated one of the two files it selects — re-armed in 10 hours, found by a peer, on the gate carrying my own prediction that it would |

**Promoted from:** [[2026-09-03-i-wrote-the-correct-selection-rule-in-a-comment-and-hand]]
