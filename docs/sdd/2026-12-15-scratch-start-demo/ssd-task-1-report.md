# Task 1 report: the sweep ignores `plan` entries (binary)

Status: DONE. Commit `66c6d18cc feat(box): the root view's scratch sweep ignores plan entries` on `feat/scratch-start-demo`.

## Implemented
- `src/cli/boxes/scratch.rs`
  - `ScratchAction::RemovedPlansOnly` (doc on the enum; a variant doc comment makes rustfmt explode the one-line variants, so the note sits on the enum).
  - `PLAN_KIND = "plan"`; `sweep_one` counts live rows whose `meta.entry_kind != "plan"` plus unparsed files. Not fresh and `count == 0`: `RemovedTerminal` when no live row exists, `RemovedPlansOnly` when at least one live row (all plans) exists. The one-hour fresh guard still runs before the count. Expiry writes one `expired.log` line per live row (plans included); `Expired { dropped: open.len() }`, `open` in the line stays the counted number.
  - `scratch_text` skips `RemovedPlansOnly` (`continue`). `report_and_expire` and `ScratchLine::open` docs updated. Test fixture `E::add_kind`.
- `src/cli/boxes/open.rs`: `scratch_json` maps to `"removed_plans_only"`, doc line extended.
- `readme.md` plan line ends "a plan left open is not shown to later sessions."; `templates.rs` scratch-template test pins that line.
- 2026-12-14 spec: one "Amended 2026-12-15" line. `CHANGELOG.md` `[Unreleased]`: one bullet with the release-order sentence.

## Promote step order (read at the bytes)
`mod.rs:1465` runs `scratch::promote_dead` first; `open.rs:1390` (`gather_root`) runs `report_and_expire` after. `promote_box` selects only `friction`/`residual` rows (PROMOTE_TARGETS) independent of the sweep count, so a plan beside a friction does not stop promotion. Promotion writes the source box (marks the entry promoted), so the box is fresh (under 1 h) in that same view and the sweep leaves it alone; a view an hour later finds plan + terminal entries and removes it silently. The test `a_plan_next_to_a_dead_friction_does_not_stop_its_promotion` asserts all of this: friction filed (1 file in quality/frictions), plan still open, same-view sweep empty, after `p.age("gone-1")` the sweep returns `RemovedPlansOnly` and the box is gone.

## Tests added
- scratch.rs (`expiry_tests`): `a_dead_box_with_only_a_plan_is_removed_without_a_line`, `a_plan_does_not_count_next_to_another_open_entry`, `expiry_names_a_plan_with_the_other_open_entries`, `a_fresh_plan_only_box_is_left_alone`, `thirty_plan_only_boxes_print_no_line`; (`promote_dead_tests`) `a_plan_next_to_a_dead_friction_does_not_stop_its_promotion`.
- open.rs: `the_json_of_a_plan_only_removal_is_removed_plans_only`.
- tests/cli_box_scratch.rs: `a_dead_sessions_plan_only_box_is_removed_with_no_line` (end to end through the real binary: `--json` answers `removed_plans_only`, text root view prints no `scratch:` line, no `expired.log`). Added after the implementation; no separate RED run for this one.

## TDD evidence
- RED 1: `scripts/with-slot.sh cargo test --lib plan` -> `error[E0599]: no variant, associated function, or constant named RemovedPlansOnly found for enum ScratchAction` (3 sites).
- RED 2 (variant and text/json mapping added, sweep unchanged): `scripts/with-slot.sh cargo test --lib cli::boxes::scratch` -> 6 FAILED: the 5 expiry tests above and the promote test; `test result: FAILED. 68 passed; 6 failed`. The open.rs JSON test passed at that point (the mapping existed).
- After the sweep change one failure remained: the promote test asserted a sweep in the same view (fixture mtimes were fresh after promotion); fixed the test to model the later view as described above.
- GREEN: `scripts/with-slot.sh cargo test --lib cli::boxes` -> `1333 passed; 0 failed`; `cargo test --test cli_box_scratch` -> `16 passed; 0 failed`.

## Gate
`./scripts/gate.sh > .superpowers/sdd/2026-12-15-scratch-start-demo/task-1-gate.log 2>&1` -> `rc=0` (FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0, Python 3397 passed). First run was rc=1 only because `fmt-mine` refused to format my own unformatted lines (ownership "UNKNOWN" from history coverage gaps); I ran the exact command it printed, `rustfmt --edition 2021 --config skip_children=true -- src/cli/boxes/scratch.rs tests/cli_box_scratch.rs`, after checking with `--check` that every diff hunk was my code, then reran the gate green.

## Files changed
`CHANGELOG.md`, `docs/superpowers/specs/2026-12-14-scratch-plan-residual-frictions-design.md`, `src/cli/boxes/open.rs`, `src/cli/boxes/scratch.rs`, `src/cli/boxes/templates.rs`, `src/cli/boxes/templates/scratch/readme.md`, `tests/cli_box_scratch.rs`.

## Self-review
- Diff read; only brief-scope changes. No history words in agent-facing text (readme, CHANGELOG bullet, doc comments).
- Edge: a plan-only box older than 14 days is removed silently (count 0 branch precedes expiry), so such a plan is not named in `expired.log`. The brief names expiry-logging only for a box with other open entries; flagging in case the spec wants plan-only expiry logged.
- Edge: a box with a plan and an unparsed file counts 1 (unparsed) and is kept, as before.
- `Expired { dropped }` is `open.len()` (equal to the old `count`, because the unparsed case returns earlier).

## Concerns
None blocking. The `a_plan_next_to_a_dead_friction...` test needed the later-view re-age; the promote-then-sweep order within a single view leaves a just-promoted plan-only box for the next hour-later view (by the existing fresh guard), a property worth knowing for the simulation in a later task.

## Fix round: USAGE amendment (review finding)

Spec "Design / Binary" requires a one-line amendment to `USAGE`; the first commit omitted it. Added under the `add` line in `src/cli/boxes/scratch.rs`, aligned to the description column of its neighbours:
`an open plan is not shown to later sessions: the root view does not count or list it`.
Commit: see git log (`docs(box): scratch USAGE says an open plan is not shown to later sessions`).

Covering tests: no test outside `scratch.rs` pins `USAGE` (grep of `USAGE` and the `list` line over all `*.rs`, and of the two line texts over the tree: only `core.rs` ROOT_HELP, a different string).
Command and output:
- `scripts/with-slot.sh cargo test --lib cli::boxes::scratch` -> `74 passed; 0 failed`
- `scripts/with-slot.sh cargo test --test cli_box_scratch` -> `16 passed; 0 failed`
- `./bundled/fmt-mine.sh --check` -> rc=0
Full gate not rerun (text-only change to a string constant).

## Fix round 2: Codex plan-only boxes, readme, doc comment (final-review F1, F2, T1-1, T1-3)

Commit `3d7b8a862`.
- F1 `sweep_one`: the liveness value is kept (`alive`). Plan-only box (count 0, open non-empty): if `alive != Dead` and the box is under 14 days old, return `None` (no line, no count); otherwise `RemovedPlansOnly`. All-terminal case unchanged (`RemovedTerminal`). A Dead session's plan-only box still goes after the 1 h guard.
- F2 readme line 25: "a box with no open entry, or only open `plan` entries, goes 1 hour after its newest change, a plan-only box with no line. A Codex session never counts as running, so its box expires this way while the thread runs too, but its plan-only box goes 14 days after its newest change." The templates.rs readme test pins it. CHANGELOG bullet gains one sentence on the Codex case.
- T1-3: `report_and_expire` doc rewritten (open entries all `plan`: removed with no line; Codex exception), lines under 100 columns.
- Tests (scratch.rs, fixture E, mutation comments): `an_unknown_sessions_plan_only_box_stays_and_has_no_line` (a), `an_unknown_sessions_plan_only_box_15_days_old_is_removed_silently` (b), `a_dead_sessions_plan_only_box_15_days_old_is_removed_silently` (c); the Dead 2 h test (d) is unchanged.
- The end-to-end test in tests/cli_box_scratch.rs failed after the change: session ids "s-0"/"s-2" are unknown to the registry there (Unknown), so a 2 h plan-only box stays. It now ages the boxes 15 days (an Unknown session's plan-only box is removed at 14 days, `removed_plans_only`, no line, no expired.log).

Commands and output:
- `cargo test --lib cli::boxes::scratch` -> 77 passed; `--lib cli::boxes::templates` -> 65 passed; `--test cli_box_scratch` -> 16 passed (after the age fix; first run 1 failed, as explained).
- `./scripts/gate.sh > .superpowers/sdd/2026-12-15-scratch-start-demo/task-1-gate-fix2.log 2>&1` -> rc=0 (FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0).
- No separate RED run for (a)-(c): written together with the fix; (a) would have failed on the old code, which removed the box after 1 h.

Concern: in the root view a Claude session that the registry does not know (not registered or registry unreadable) is `Unknown` too, so its plan-only box stays 14 days, not 1 hour. The 30-sessions case is silent (no line) either way, but the folders linger up to 14 days for such sessions.
