---
kind: entry
status: fixed
title: A box verb gets a state folder and box.state_dir() but the write-door guard forbids it to write a file, so the folder is always empty
anchors:
- src/cli/boxes/run_verb.rs sha256:9c3ba1d5e6015ce6a23ea44f75d3709f6cf02429cf30781b16ae30d68a5afd3c
- src/cli/py/codescout.py sha256:81a363b8e1ec7e3f32d17ae28699fe8e745111fd749ef0f9c096d4fb588b5725
- tests/test_box_verbs_write_only_through_the_door.py sha256:ef0e260c1c30640fa10617b7e8bbf8b848ee858ae22270f8ec595992218073de
claimed_by: claude-session-2026-12-17-triage
closed: 2026-12-17
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-17 open -> taken codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:claimed_by codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 taken -> landed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

**Summary:** Two surfaces of the box verb runner disagree. The runner makes a state folder for each verb run and names it in `CODESCOUT_BOX_STATE`, and the helper hands it out as `codescout.box.state_dir()` ("The absolute folder the box keeps its state in; git ignores it."). But `tests/test_box_verbs_write_only_through_the_door.py` fails any verb that opens a file for writing, `os.makedirs` included, and the helper has no write for that folder. A verb author who reads the runner or the helper writes state there, and the gate's Python lane fails. Affected: every author of a box verb.

**Symptom:** `python3 scripts/python-tests.py` on 0d8404877:
```
FAILED tests/test_box_verbs_write_only_through_the_door.py::test_no_verb_opens_a_file_for_writing
{'/home/marius/work/claude/codescout/docs/boxes/context-engineering/claude-patterns/scripts/snapshot.py': ['216: os.makedirs()', '220: open with ...
```

**Reproduction:** HEAD e03f80bd9de45f51d5f56477da75699e0cf8a87e.
1. Read `src/cli/boxes/run_verb.rs:15` (the `CODESCOUT_BOX_STATE` row) and `src/cli/py/codescout.py:627` (`_Box.state_dir`).
2. Write a verb that saves a file under `codescout.box.state_dir()`.
3. Run `python3 -m pytest -q tests/test_box_verbs_write_only_through_the_door.py`: it fails.
4. `find .codescout/box/state -mindepth 3 ! -name .gitignore -path '*/*/*/*'` prints nothing: all 10 per-collection state folders hold only their `.gitignore`. The only state files are the core's batch records in `.codescout/box/state/batched/`.

**Root cause:** `run_in_box` makes the folder (`src/cli/boxes/run_verb.rs:236`, `make_state_dir`) and passes it (`:251`); `_Box.state_dir` (`src/cli/py/codescout.py:627`) returns it. The door guard (`tests/test_box_verbs_write_only_through_the_door.py`, added in aaa83c94f) forbids `open` with a write mode, `os.makedirs`, `.write_text` and the rest on any path, so no verb can use the folder. Two rules, no owner of the conflict.

**Evidence:** found while building the `snapshot` verb of `context-engineering/claude-patterns`; recon entry [[2026-12-13-claude-patterns-snapshot-a-box-verb-wrote-its-state-file]]. The verb was changed to write no file (10a54b21f).

**Fix:** a decision, not yet made. Either (a) remove the surface: `CODESCOUT_BOX_STATE`, `box.state_dir()` and the `make_state_dir` call in `run_in_box`, with the runner doc row; or (b) give the helper a door write for the state folder (for example `codescout.box.save_state(name, text)`) and let the guard admit it. (a) is simpler and matches what the verbs do today; (b) keeps a place for a verb that needs memory between runs.

**Tests added:** (b) was chosen by the operator on 2026-12-17 and landed in `e8510bd26`. `tests/test_py_helper_module.py`: 11 tests of `box.save_state` (write, replace with no other file left, 7 refused names, missing folder not made, variable unset, bytes refused); 12 were red before the method existed. `tests/cli_box.rs::a_verb_saves_state_through_the_helper_and_git_status_stays_clean`: a verb saves state through the runner and git stays clean. `tests/test_box_verbs_write_only_through_the_door.py`: a new read form pins that a verb using `save_state` and `open()` to read passes the guard. Mutations caught: `.gitignore` allowed, missing folder made, rename skipped (also fails the cli_box test), bytes accepted, slash allowed.

**Resume:** the owner of the box runner chooses (a) or (b). For (a), see the measurement below: it is larger than the three removals named under Fix.

**Measured 2026-12-17 (git grep at 57558aaa8):** no verb under `.codescout/scripts/` or `docs/boxes/*/scripts/` reads `state_dir()` or `CODESCOUT_BOX_STATE`; the only hit is `delenv` in `docs/boxes/context-engineering/claude-patterns/scripts/tests/test_snapshot.py:53`. But the per-collection state folder is part of the box lifecycle, and `run_in_box` is the only code that makes it:
- `box end` removes it (`release_folders`, `src/cli/boxes/end.rs:415`), prints a `released:` line, and `docs/conventions/sprint-box.md:17,53` tells agents so.
- The root view prints `box missing:` for a state folder with no box (`src/cli/boxes/open.rs:1622`, comments at `:1834` and `:1848`).
- Tests that use the folder as intended: `tests/cli_box.rs:1137` (`state_written_by_a_verb_leaves_git_status_clean`), `:405-416`, `:571`, `:9930` (`end_leaves_the_scripts_folder_and_removes_the_state`), `src/cli/boxes/mod.rs:2580`, `tests/test_py_helper_module.py:361-370,501`.
- Not affected: `.codescout/box/state/batched/` and the `changes` baselines call `make_state_dir` themselves (`batch.rs:228,279`, `changes.rs:366`).
So (a) also changes `box end`, the `box missing` line and about 8 tests. (b) leaves all of them as they are: `save_state` lives in `src/cli/py/codescout.py`, which the guard does not scan as a verb, so the guard needs no change. Cost of (b): one helper and its test, for a use no verb has today.

## Fix provenance

- **SHA:** `e8510bd26f897ff150d63d0e48c0ac46962e0bf1` (`experiments`)
- **patch-id:** `8c791fcdbf9b70902f84de3410bde1e426382136`

## Closed

Verified 2026-12-17: gate green on the branch tip (FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0), merged in experiments, not pushed. The state folder now has a write path for a verb. Not done: no verb uses save_state yet, so no real verb has run it outside the tests.
