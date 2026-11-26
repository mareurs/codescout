---
kind: entry
status: done
title: Deferred minors of the reaffirm and shared-anchor fixes (dfbfd847f, fde13c3b5)
closed: 2026-11-26
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 edited:title codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-26 open -> done codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
status_since: 2026-11-26
---

**What is open.** Two fixes of the phase B review (plan `docs/superpowers/plans/2026-11-25-reaffirm-anchored-kinds-and-shared-anchors.md`) passed their Opus reviews with no Critical or Important finding, and left these Minor findings and one decision.

**Decision (built on 2026-11-26: see the ruling below).** `check` and `decisions` judge only entries of kind `decision` (`judge_box_with` in `src/cli/boxes/timeline.rs` returns nothing for a box without a decision). A stale anchor of a `law` is therefore never reported, and `reaffirm` re-hashes a law's anchors without any verb having judged them. S2 delivers by the path of an anchor and does not need the hash. Decide whether laws should be judged (then `decisions()` in `timeline/mod.rs` and `judge_box_with` take the kinds of `anchored_kinds`) or whether `reaffirm` on a law should say that it only confirms.

**Task 1, `reaffirm` for the kinds a box anchors (`dfbfd847f`).**
- The non-decision branch of the left-force refusal (`decisions.rs` about 571-590) has no test: needs a `dropped` law, asserting that `add --kind law` is named, `supersede` is not, and nothing is written.
- Test (b) anchors only `[law]`; the kind list is never tested with two kinds (`[law, gotcha]`).
- Test (c) guards the default and was green on the behaviour before the change; it is not evidence for the fix.
- `src/cli/boxes/write.rs` `reaffirm_subject` (about 1911-1914): the archived-entry hint says `supersede` for every kind; for an archived law `supersede` refuses and tells the agent to add `decision` to the laws readme.
- Stale text: the doc comment at `write.rs:513` ("only a decision takes them"); `decisions.rs:513` is about 150 columns wide and says "a blocked or deferred decision"; `decisions.rs:565` leaves the box name without backticks.
- `box_supersede_tracked` does not check `anchored_kinds` before it writes (a box that declares `decision` but lists `anchored_kinds` without it files the entry, then `set_anchors` refuses; the hint names `reaffirm`, which refuses too). No live box has that shape.

**Task 2, `shared_anchor_kinds` (`fde13c3b5`).**
- The `add` summary in `src/cli/boxes/core.rs:33` still says an overlapping anchor refuses the add and that `related:` lists word matches only: false for a box that sets the key (bugs). The doc comment of `file_decision` (`decisions.rs` about 713-715) says the same.
- The tests call `file_entry_in` with a fixture that sets `shared_anchor_kinds: [finding]` and no `anchored_kinds`, a configuration no CLI `add` reaches; a mutation "new AND held kind are both in the list" passes. Add a test of a shared new kind beside a held entry of a kind that is not shared, give the fixture `anchored_kinds`, and add a CLI sibling of `add_with_distinct_from_files_the_entry_and_names_the_held_entry_as_related` that asserts `related: <key> [anchor];` without `distinct_from`.
- The `related` list is capped at `RELATED_SHOWN` = 3, anchor matches first, unranked, newest first: with four or more bugs on a file the real duplicate can be cut (the refusal named every holder). Rank the anchor matches by `related_by_words` before the cap; optionally print the total.
- `shared_anchor_kinds` naming a kind that is not in `anchored()` does nothing, silently. A load-time check (shared ⊆ anchored) would refuse it.
- Wording: the contract line `shares anchors: bug` could read `bug may share one`; the bugs readme sentence says "the others" (at most three are printed), and `related:` is also a declared field of the bugs box.
- A new shared-kind entry is filed beside a held entry of a kind that is not shared, while a new `decision` beside a held `bug` refuses (as the plan says). Record it in the key's doc comment (`schema.rs` about 129-132) if intended.

**Where it came from.** The Opus reviews of 2026-11-25 (`a6a824cc160cea531`, `a9ee31f5ccb51885e`) and the report of the phase B review, `docs/research/data/2026-11-25-phase-b-review/2026-11-25-phase-b-review.md`.

**What would close it.** A ruling on the judging question, and one small change that takes the first bullet of Task 2 (the help text) and the `related` ranking; the rest may stay as noted.

**Ruling of 2026-11-26 (operator, with the architecture review).** The question "should laws be judged" is answered: judge every anchored kind, as one concept, an anchored entry (a kind its box lists in `anchored_kinds`). The split between `decision` and `law` is the change mode: a decision changes by succession (a new dated entry, `supersede`), a law or gotcha changes by amendment with a confirm (`reaffirm`). `bug` stays out of judging: about 34 anchored bugs would be flagged whenever their files change. An in-place edit of a law is allowed, and logged. The logging is built (`147917bf1`..`9658189c8`: the `entry` object in the `call:box` row; spec `docs/superpowers/specs/2026-11-26-law-edit-usage-row-design.md`). **Built on 2026-11-26:** the judge change, as the readme key `judged_kinds` (spec `docs/superpowers/specs/2026-11-26-judge-anchored-kinds-design.md`, plan `docs/superpowers/plans/2026-11-26-judge-anchored-kinds.md`, commits `d1e2e66b8` to `66fe3ff31`; its deferred minors are [[2026-11-26-deferred-minors-of-the-judge-anchored-kinds-work-632b8dda5]]). The next sentences give the scope the spec settled. It touches the literal `decision` check in `DocSet::is_decision` (about ten call sites in `timeline/mod.rs`, `timeline/load.rs`, `cli/boxes/timeline.rs`) and four consumers (`check`, the hot view, the open view's `box_decision_counts`, the `decisions` verb); `in_force` goes by the status names `superseded` and `dropped` and not by the readme status classes, so `done` and `adopted` need one rule. See the friction entry [[2026-11-26-box-judging-the-residual-names-two-functions-to-widen-the]].

## Closed

The closing conditions of this entry are met. The judging ruling is built (judged_kinds, d1e2e66b8 to 66fe3ff31). The `add` help and the `related` ranking were fixed in ea20833aa. 30f6bc6d5 fixed the archived-entry hint (an archived law names `add --kind law`), the stale `only a decision takes them` and `blocked or deferred decision` comments, added a test of the left-force refusal for a dropped law, and added a `box check` finding for a `shared_anchor_kinds` kind that `anchored_kinds` does not list.

Not worked, by the entry's own words ("the rest may stay as noted"): the two-kind list test, test (c) as no evidence, the shared-kind test fixture without `anchored_kinds` and the CLI sibling test, `box_supersede_tracked` not checking `anchored_kinds` (no live box has that shape), the `shared anchors: bug` wording, the total count beside the capped `related` list, and the schema.rs doc line on a shared kind filed beside a held entry of another kind. They stay readable in the body above.
