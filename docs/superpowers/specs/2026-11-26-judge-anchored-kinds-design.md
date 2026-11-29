---
anchors:
- src/librarian/lifecycle/schema.rs#CollectionSchema/judged sha256:ce1176176fc708e009b8c05821633a7255669be38da6c2d23361fd2d2bc51609
- src/librarian/lifecycle/timeline/mod.rs#assess_anchors sha256:11a814e6c8fd4431399c72dd36ecfe2f083f4a0368162c2e4bc2addf5dc292df
- src/cli/boxes/judge.rs#judge_box_with sha256:6a40eb19a9c3cfcb2b7f491ce338ea33520ad60b133bd24058dc72399d58bd5d
- src/cli/boxes/timeline.rs#box_views sha256:d88689d7fac26de50483bd86880bde6862162f12a2059dcd497bcbf10247596a
- src/cli/boxes/check.rs#judged_kind_problems sha256:1c7e689279d0c3610305e8baa33e4403b6c5a24e33efdadf69aa4a2e02e3b0f4
---

# Judge every anchored kind that a box declares: one concept, an anchored entry

Date: 2026-11-26. Size: a project (about 8 touch points, one new readme key). Status: awaiting approval.

## Intent

An entry that rests on files can go stale: the code under its anchor changes, or the target disappears. Today only entries of the literal kind `decision` are judged. A stale anchor on a `law` or a `gotcha` is never reported, and `reaffirm` re-hashes a law's anchors without any verb having judged them. The operator wants one concept: an anchored entry, judged the same way whatever its kind is called.

## The concept

An **anchored entry** is an entry whose kind its box lists in `anchored_kinds`. It rests on files, and it can be stale. Two things differ between kinds, and both are already data in the box readme:

- how an entry changes: a `decision` by succession (a new dated entry, `supersede`), a `law` or `gotcha` by amendment with a confirm (`reaffirm`);
- whether the box wants staleness reported for the kind. This spec adds the key for that.

## Goals

- `check`, the hot view, the open view's counts and the per-box `decisions` verb judge every kind that the box lists in `judged_kinds`.
- A stale anchor on a law is reported with the reason that `check` gives for a decision: `anchor <target> changed` or `anchor <target> is gone: <why>`.
- No behaviour change for a box that does not set the new key.
- One rule for "in force" that holds for every judged kind.

## Non-goals

- The history stays decision-only: `timeline`, `decisions --at DATE`, the supersession chain, `in_force_at`. A law has no dated chain to show.
- No judging of `bug`. About 34 anchored bug entries would be flagged whenever their files change. `bugs` keeps `anchored_kinds: ["bug"]` and sets no `judged_kinds`.
- No refusal of an in-place edit of a law. The edit is logged already (spec `2026-11-26-law-edit-usage-row-design.md`).
- The reasons that follow citations (`RestsOnEnded`, `RestsOnSuspect` and the others) apply to `decision` only. A non-decision kind is judged by its anchors alone.

## Anti-goals

- A second way to say "anchored". The new key names a subset of `anchored_kinds`; it does not define a new kind class.
- A silent no-op. A `judged_kinds` entry that the box cannot judge must show up in `check`.

## Constraints (verified on 2026-11-26)

- The kind check is the literal `decision` in `DocSet::is_decision` (`src/librarian/lifecycle/timeline/load.rs:215`), used by `assess` and `ended_after` (`timeline/mod.rs`), `decision_of` and the cited-path walk (`load.rs`), and `box_views` and `judge_box_with` (`src/cli/boxes/timeline.rs`).
- `box_views` (`timeline.rs:189`) is the one seam that `judge_box_with`, `box_decision_counts` and `decisions` share. It keeps entries with `DocSet::is_decision(doc)` (line 205). Its `only` argument names one box; with `None` it walks every box of the set.
- Two guards decide whether a box is judged at all, before `box_views` runs. `judge_box_with` (`timeline.rs:627`) returns early unless the loaded node holds an entry of kind `load::DECISION_KIND`. The open view (`open.rs:205`) calls `box_decision_counts` only when the readme's `entry_kinds` contains `"decision"`. A `laws` box has no `decision` kind, so both guards skip it today, whatever `box_views` does.
- `reports` (`timeline.rs`, about line 281) judges each held entry with `judge::assess(set, doc, hash)`.
- `judge_box` has two callers: `check.rs:230` and `suspect_reasons` (the hot view). `box_decision_counts` serves the open view.
- `anchor_reasons(meta, hash) -> Vec<Reason>` (`timeline/mod.rs`) gives the anchor reasons alone. It exists since commit `d5c15fb1e`.
- `CollectionSchema::anchored()` (`schema.rs:194`) falls back to `["decision"]` when `anchored_kinds` is empty. The new key follows the same pattern.
- `in_force(meta)` (`timeline/mod.rs:39`) is true for any status except `superseded` and `dropped`. The `laws` readme declares both names, so it works for laws as it is.
- The `shared_anchor_kinds` key means "may be filed beside a live entry that holds an overlapping anchor" (`schema.rs:183`). It is not reused here.

## Approaches

1. **A new readme key `judged_kinds`, default `decision`. Chosen.** An opt-in list that is a subset of `anchored_kinds`. Existing boxes do not change. The `laws` readme adds `judged_kinds: [law, gotcha]`.
2. Derive "judged" as `anchored_kinds` minus `shared_anchor_kinds`. Rejected: it ties two meanings to one key. A box that lets two laws share an anchor would silently stop judging laws.
3. Judge every anchored kind. Rejected: it floods `check` with the about 34 anchored bugs.

Costs, against the build-for-the-agent rules: it adds one readme key (a surface the box owner must know), and the default is the safe one. It replaces no existing way.

## Design

**The key.** `CollectionSchema` gains `judged_kinds: Vec<String>` and a method `judged(&self) -> Vec<&str>` that returns `judged_kinds` when non-empty, else `["decision"]`, as `anchored()` does.

**The check.** `check` reports a finding for a `judged_kinds` entry that is not in `anchored()`. The box keeps working: that entry is not judged, and `judged()` leaves it out. The finding goes into the `problems` list of the `check` findings. (My call: a finding, not a load refusal.) A kind that `entry_kinds` does not declare is malformed, as for the other three kind-list keys: the readme gives no collection, and the box does not load. That case reuses `parse_kind_list` and is not a finding.

**The seam.** `box_views` gains a parameter, the kinds to keep. A call that names one box passes that box's `schema.judged()`. The all-box call passes `["decision"]` (see "Scope of the views").

**The two guards.** Both change from "the box holds or declares a decision" to "the box has judged kinds, read from its readme". `judge_box_with` uses `loaded.schema.judged()` and the held entries of those kinds. The open view checks that the readme's `entry_kinds` contains at least one of `judged()`. `box_decision_counts(root, dir)` has no `LoadedCollection`, so it loads the readme of `dir` to get `judged()`.

**The judgment.** For an entry of kind `decision`, `reports` and `judge_box_with` call `judge::assess` as today. For any other judged kind they call a new function `judge::assess_anchors(meta: &EntryMeta, hash) -> State`: `Suspect(reasons)` when `anchor_reasons` is not empty, `Fresh` when there are anchors and none is stale, `Unanchored` when there are none. `supersedes_target_live` is empty for a non-decision entry.

**In force.** Unchanged: `in_force` by the status names `superseded` and `dropped`. (My call.) A box that judges a kind but declares neither status is reported by `check`: its entries are always in force.

**The output.** In the `decisions` text, a line for a kind other than `decision` carries the kind in parentheses: `- [[key]] (law) in-force since 2026-11-01, suspect: <title>`. The JSON of `decisions` carries `kind` on each entry. The empty text `decisions: no box holds a decision` stays. Only the root view can print it, and the root view is decision-only. A call that names one box always prints its header, with zero counts for a box that holds none. (Corrected after the plan scout: the first draft changed the empty text.)

**Scope of the views.** Only `codescout box <key> decisions` lists judged kinds other than `decision`. The root all-box `decisions` view stays decision-only: its header, its JSON key and its "no box holds a decision" text do not change, and it needs no per-folder map of judged kinds. (My call, after the Snow Lion's review. Today one box, `laws`, judges a non-decision kind. Revisit when a second box sets a non-decision `judged_kinds`: then the root view and its map earn their place.)

**History stays as it is.** `at_reports`, `timeline` and `in_force_at` must keep seeing decisions only. `decisions --at DATE` filters the views to `decision` before it reports.

**Existing laws.** No data migration. The 11 anchored laws bound the flags that the first `check` after this change can raise, and each flag has a remedy (`reaffirm` or `close`). (My call.)

**No remedy text.** Neither `check` nor the hot view prints a remedy after a reason: `Reason::AnchorGone` reads `anchor <target> is gone: <why>` and nothing more. A law gets the same words, and no remedy text is added. (Corrected after the plan scout. The first draft assumed a remedy text.)

**New entries.** A law filed with `new` is judged from its first commit, like any entry of a judged kind. (My call.)

**The hot cap.** The hot view reads the suspect flags by entry key and does not look at the kind, so it needs no change. The `laws` readme already sets `hot_cap: 12`. A suspect law is flagged, ranks in the flagged group before plain open entries, and counts toward the cap like any flagged entry. (Corrected after the plan scout. The first draft said the readme sets no cap.)

**The readme.** `docs/boxes/knowledge/laws/readme.md` adds `judged_kinds: [law, gotcha]`. The one line that documents the key goes in `.codescout/harness.md`, beside the `memory_kinds` sentence (line 34). That is the only place that names the box readme keys for an owner.

## Left to the builder

- The exact wording of the two `check` findings.
- Whether the open view's counts line says "decisions" or a neutral word when a box judges a law.

## Known limits

- A law with no anchors is `Unanchored` and never suspect. That is the same as a decision without anchors.
- Reason 3 (rests on a suspect decision) does not exist for laws: a law cites nothing that is judged.
- The `check` list `suspect decisions (N):` also lists suspect laws under that heading. Renaming it would change an existing output for no gain.

## Tests

- A law whose anchored code changed is `suspect` in `check`, with `anchor <target> changed`; the same box without `judged_kinds` reports nothing.
- A law with a deleted anchor target is `suspect` with `is gone`.
- The hot view flags a suspect law and the open view's count includes it.
- `bugs`-shaped box (anchored `bug`, no `judged_kinds`): `check` reports no stale anchor, as today.
- `judged_kinds` naming a kind outside `anchored_kinds`: one `check` finding, no panic.
- A judged-kind box with neither `superseded` nor `dropped`: one `check` finding.
- `decisions --at DATE` and `timeline` list no law.
- The root all-box `decisions` view lists no law, and its text is the same as before. Its JSON gains `"kind": "decision"` on each entry, a field added for every view.
- `codescout box <laws box> decisions` lists a stale law with `(law)` and its reason.
- A box with a `law` kind and no `decision` kind is judged by `judge_box_with` and counted by the open view (the two guards).
- The `decisions` text shows `(law)` for a law and no marker for a decision; the JSON has `kind`.
- A unit test of `assess_anchors` with three states: fresh, stale, unanchored.
- Existing tests of decision judging stay green without change.
