---
kind: entry
status: fixed
title: '`codescout box` lists a root verb under `root verbs:` but cannot run it: `codescout box <verb>` reads the verb as a box key'
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'RESOLVED: a root verb has a documented way to run through box; a debug binary built from 7492eb556 ran codescout box repoint from docs/issues (the verb answered with its own refusal for empty moves).'
---

**Summary:** `.codescout/scripts/<verb>.py` is a root verb, and `codescout box` prints it under `root verbs:`. `codescout box repoint` answers `NOT SHOWN — no collection "repoint" has a readme`. The verb runs only as `codescout py .codescout/scripts/repoint.py`.

**Symptom:** `NOT SHOWN — no collection "repoint" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one`.

**Reproduction:** HEAD `0c605e234`. Add `.codescout/scripts/repoint.py` with a docstring. `codescout box` lists `- repoint: ...` under `root verbs:`. `codescout box repoint '{}'` is refused as above. `codescout py .codescout/scripts/repoint.py` runs it.

**Root cause:** `run_a_verb` (`src/cli/boxes/mod.rs`) took every call as a box key plus a verb, and `run_verb_with` loaded a collection, so no path ran `.codescout/scripts/<verb>.py` of the root. The branch `(None, Some(_))` of `show` was unreachable and answered `a verb needs a box key`. Measured by the refusal quoted in Symptom.

**Evidence:** The two outputs above, from one session on 2026-11-22.

**Fix:** `as_root_verb` and `effective_args` (`src/cli/boxes/mod.rs`) rewrite `box <name> [args]` into a call with no key when no box has that key and the script can run; `run_root_verb` (`src/cli/boxes/run_verb.rs`) runs it through `launch`, with no box variable, no state folder and no commit. A box of the same name wins; a core name never runs.

**Tests added:** `a_root_verb_runs_through_box_and_a_box_key_wins_over_a_root_verb_of_its_name` and `the_row_of_a_root_verb_run_has_a_null_key_and_the_verb_name` in `src/cli/boxes/mod.rs`; `a_root_verb_runs_through_py_with_the_project_and_no_box_variables` and `a_missing_root_verb_is_refused_and_the_root_verbs_are_named` in `src/cli/boxes/run_verb.rs`. A mutation that drops the box-wins check fails the first. A built binary ran `codescout box repoint` from `docs/issues` and showed the verb help.

**Resume:** none.

## Fix provenance

- **SHA:** `7492eb556` (`experiments`)
- **patch-id:** `f52b433d0cb572ac0d2c9183c79568e363fb0973`
