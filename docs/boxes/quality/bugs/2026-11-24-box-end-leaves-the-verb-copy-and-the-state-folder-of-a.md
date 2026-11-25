---
kind: entry
status: fixed
title: box end leaves the verb copy and the state folder of a stream made from a bundle template, so the root view reports them as boxes missing
closed: 2026-11-24
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:ff325b62-5287-4318-9995-60cd55853f6a'
- '2026-11-24 open -> fixed codescout:ff325b62-5287-4318-9995-60cd55853f6a'
severity: low
status_since: 2026-11-24
---

**Summary:** `codescout box <key> end` moves the entries of a stream to `docs/trackers/streams/archive/<key>` and nothing else. A stream made from a template that carries a verb (the `sprint` template) leaves `.codescout/box/scripts/<key>/` (the verb and its test) and `.codescout/box/state/<key>/` behind.

**Symptom:** After `end`, every `codescout box` call prints `box missing: .codescout/box/scripts/<key> (no collection with that key has a readme)` and the same for `state/<key>`. The gate's Python lane (`scripts/**/tests`) keeps running the copied `test_sweep.py` of every ended sprint.

**Reproduction:** In a clone of `experiments` at 226d235b7: `codescout box new sprint plan-q --title "plan q"`, commit, `codescout box plan-q add --kind note ...`, `close ... done`, `codescout box plan-q end`, commit, `codescout box | grep "box missing"`. Two lines are printed. `git rm -rq .codescout/box/scripts/plan-q && rm -rf .codescout/box/state/plan-q` removes both, and the next `codescout box` prints none.

**Root cause:** `ended` in `src/cli/boxes/end.rs` moves the stream folder and reads no other path; `grep scripts src/cli/boxes/end.rs` has no match. `box new` copies the verbs into `scripts/<key>/` (harness.md, "Making a box"), so the copy is owned by the box and `end` does not release it.

**Fix:** not done. Options: `end` removes or archives `scripts/<key>` and `state/<key>` and names them in the git lines it prints; or `box new` does not copy a verb for a stream. Until then `sweep` of the sprint template prints the removal line, and `docs/conventions/sprint-box.md` carries the step.

**Found by:** the whole-branch review of the sprint box (plan `docs/superpowers/plans/2026-11-24-sprint-box.md`).

## Closed

Fixed in f495b3dee (patch-id d4c60c600e01). end now removes `.codescout/box/scripts/<key>` and `.codescout/box/state/<key>` after the move. The verb copy goes only when git holds it with no change below it; a copy git does not hold, or with changes, stays and is named on a `left:` line. The state folder goes always (its own .gitignore keeps it out of the repository). The answer names the removed folders on a `released:` line and the printed git lines stage each tracked one. The sprint template's sweep and docs/conventions/sprint-box.md no longer carry the manual cleanup. Not run: an end-to-end call of the built binary; the unit tests call end_in on real git repos.
