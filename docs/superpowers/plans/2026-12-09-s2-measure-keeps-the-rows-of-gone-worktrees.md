# The S2 measure keeps the rows of gone worktrees: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `s2_live_measure.py` counts and names the rows of gone worktrees (judged live, from a snapshot, unjudged, other), and judges a gone worktree from the snapshot of its last run.

**Architecture:** One script gains a snapshot store (`<root>/.codescout/s2-roots/<key>.json`), a four-way root class and one extra output line. The rule of Gate 2 and the numbers of (a) to (e) stay as they are for live roots. The script prints, it does not decide.

**Tech Stack:** Python 3 standard library only (the script runs under `python3 -I`); pytest for the test (light lane, `tests/test_*.py`).

**Spec:** `docs/superpowers/specs/2026-12-09-s2-measure-keeps-the-rows-of-gone-worktrees-design.md` (approved 2026-12-09).

## Global Constraints

- The script stays one file at `docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py`; no second copy, no move.
- `python3 -I`, standard library only; the measured repository's `usage.db` is opened `mode=ro`.
- Output lines that exist today (`window`, `left out`, `counted`, `(a)` to `(e)`) keep their text; only new lines are added.
- The snapshot is written only under `<root>/.codescout/s2-roots/`; a failed write never stops a reading.
- No change of the Gate 2 rule, no `--json`, no new surface for the overseer.
- Commit with a pathspec (`git commit -m ... -- <paths>`), end the message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.

## Review Focus

- The measured repository is read-only or `.codescout/s2-roots` is a file: the reading still prints, with one line saying nothing was saved (Task 1 test `test_save_snapshot_returns_false_when_the_folder_cannot_be_made`).
- A snapshot file is empty or half-written: it counts as no snapshot, the root is `unjudged`, no traceback (`test_load_snapshot_ignores_a_corrupt_file`).
- Two worktrees with the same directory name under different parents get two snapshot files (`test_two_homes_with_one_name_get_two_snapshot_files`).
- A gone root beside the repository (`<root>-sibling`) is `other`, not `unjudged`: the prefix test needs the `/` (`test_root_class_separates_a_sibling_from_a_child`).
- A row with no `project_root` counts as the checkout, as today (Task 2 test `test_a_row_without_project_root_counts_as_the_checkout`).

---

### Task 1: Snapshot store and root class

**Files:**
- Modify: `docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py` (new functions after `created_day`, before `pct`)
- Create: `tests/test_s2_live_measure_gone_roots.py`

**Interfaces:**
- Produces (all in `s2_live_measure.py`):
  - `SNAP_DIR = ".codescout/s2-roots"`
  - `root_key(home: pathlib.Path) -> str`: first 16 hex characters of `hashlib.sha1(str(home).encode()).hexdigest()`.
  - `save_snapshot(root: pathlib.Path, home: pathlib.Path, today: str) -> bool`: writes `<root>/SNAP_DIR/<root_key(home)>.json` with `{"home": str, "taken": today, "anchors": {path: [[address, key], ...]}, "created": {"<address>\t<key>": "YYYY-MM-DD"}}`, built from `load_entries(home)` and `created_day(home, address, key)`; returns `False` on `OSError`, else `True`.
  - `load_snapshot(root: pathlib.Path, home: pathlib.Path) -> dict | None`: `None` when the file is absent, is not valid JSON, or lacks `taken`, `anchors` or `created`.
  - `root_class(home, root, roots, snapshot) -> str`: `"live"` when `home in roots and home.is_dir()`; else `"snapshot"` when `snapshot is not None`; else `"unjudged"` when `str(home).startswith(str(root) + "/")`; else `"other"`.
  - `count_deliveries(dj: str | None) -> int`: the number of records of `json.loads(dj)` whose `engine == ENGINE`; `0` for `None`, empty or invalid JSON.
  - `roots_line(stats: dict) -> str`: see Task 2.

- [ ] **Step 1: Write the failing tests** in `tests/test_s2_live_measure_gone_roots.py`. Load the script with `importlib.util.spec_from_file_location` (as `tests/test_probe_roots.py` does) and bind it as `m`. Tests, each with a `tempfile.TemporaryDirectory`:
  - `test_root_class_live_snapshot_unjudged_other`: `root=/r`, an existing dir in `roots` gives `"live"`; a missing dir with `snapshot={"taken": "d", "anchors": {}, "created": {}}` gives `"snapshot"`; a missing child `/r/.worktrees/x` with `None` gives `"unjudged"`; `/elsewhere/x` with `None` gives `"other"`.
  - `test_root_class_separates_a_sibling_from_a_child`: `/r-sibling/x` with `root=/r` gives `"other"`.
  - `test_snapshot_round_trip`: build a root with `docs/boxes/b/c/readme.md` (`kind: collection`) and one entry `e.md` (`status: open`, `anchors:` list holding `src/a.py`); `save_snapshot(root, root, "2026-12-09")` is `True`; `load_snapshot(root, root)["anchors"] == {"src/a.py": [["b/c", "e"]]}` and `["taken"] == "2026-12-09"`.
  - `test_two_homes_with_one_name_get_two_snapshot_files`: `root_key(Path("/a/wt")) != root_key(Path("/b/wt"))`.
  - `test_load_snapshot_ignores_a_corrupt_file`: write `{"taken":` to the snapshot path; `load_snapshot(...) is None`.
  - `test_save_snapshot_returns_false_when_the_folder_cannot_be_made`: create `<root>/.codescout/s2-roots` as a regular file; `save_snapshot(...) is False`.
  - `test_count_deliveries`: `count_deliveries(None) == 0`, `count_deliveries("not json") == 0`, and a JSON list with two `anchored-entries` records and one `other` record gives `2`.

- [ ] **Step 2: Run** `python3 -m pytest tests/test_s2_live_measure_gone_roots.py -v`. Expected: FAIL (`AttributeError: module ... has no attribute 'root_class'`).

- [ ] **Step 3: Implement** the six names above in the script. `save_snapshot` creates the folder with `mkdir(parents=True, exist_ok=True)`, writes with `json.dumps(..., sort_keys=True)`; `import hashlib` at the top.

- [ ] **Step 4: Run** the same command. Expected: all pass.

- [ ] **Step 5: Commit** `tests/test_s2_live_measure_gone_roots.py` and the script with `feat(measure): S2 keeps a snapshot of each live root and classes a root as live, snapshot, unjudged or other`.

### Task 2: Judge gone roots from the snapshot and print the roots line

**Files:**
- Modify: `docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py` (`main`, `left_out_line` area)
- Test: `tests/test_s2_live_measure_gone_roots.py`

**Interfaces:**
- Consumes: Task 1 functions.
- Produces: `roots_line(stats) -> str` where `stats` maps each class in `("live", "snapshot", "unjudged", "other")` to `{"rows": int, "pairs": set, "deliveries": int}`; it returns exactly `roots (counted binaries): live R rows, P pairs, D deliveries; snapshot ...; unjudged ...; other ...`, with `P = len(pairs)`.

- [ ] **Step 1: Write the failing end-to-end tests.** A helper builds a git repository `repo` (one commit) with the box layout of Task 1 and a linked worktree `repo/.worktrees/wt` whose copy of `e.md` anchors `src/w.py`, and a `usage.db` with the `tool_calls` columns the script selects (`id, cc_session_id, agent_id, tool_name, outcome, input_json, project_root, deliveries_json, called_at, codescout_sha, codescout_dirty`). Rows use `codescout_sha = "abc1234"`, and every run passes `--since 2026-01-01 --sha abc1234`. A run is `subprocess.run(["python3", "-I", SCRIPT, repo, ...])` and returns stdout. Tests:
  - `test_a_gone_worktree_is_judged_from_its_snapshot`: rows of session `s1` in `repo/.worktrees/wt` (one delivery record of `anchored:b/c/e`, then an `edit_file` success on `src/w.py`); run once (snapshot saved), `git worktree remove --force repo/.worktrees/wt`, run again: stdout holds the line `roots (counted binaries): live 0 rows, 0 pairs, 0 deliveries; snapshot 2 rows, 1 pairs, 1 deliveries; unjudged 0 rows, 0 pairs, 0 deliveries; other 0 rows, 0 pairs, 0 deliveries` and `(a) (pair, entry) at an edit: 1; delivered on an earlier call: 1`.
  - `test_a_gone_worktree_without_a_snapshot_is_unjudged_and_counted`: same rows with `project_root = repo/.worktrees/never`; stdout holds `unjudged 2 rows, 1 pairs, 1 deliveries` and `gone worktree without a snapshot 2` inside the `left out` line, and `(a) ... at an edit: 0`.
  - `test_a_gone_root_outside_the_repository_stays_other`: rows with `project_root = <tmp>/repo-sibling/x`: stdout holds `other 2 rows` and `another or gone project root 2`.
  - `test_a_row_without_project_root_counts_as_the_checkout`: rows with `project_root` NULL: `live 2 rows`.
  - `test_the_run_names_what_it_saved`: after a run, stdout holds `snapshots: 2 roots saved` (checkout and `wt`) and `<repo>/.codescout/s2-roots` holds two `.json` files.
  - `test_a_run_prints_when_nothing_can_be_saved`: `<repo>/.codescout/s2-roots` is a regular file; stdout holds `snapshots: not saved (` and the reading still prints `(a)`.

- [ ] **Step 2: Run** `python3 -m pytest tests/test_s2_live_measure_gone_roots.py -v`. Expected: the six new tests FAIL (no `roots (counted binaries)` line).

- [ ] **Step 3: Implement in `main`:**
  - After `roots` is built, call `save_snapshot(root, r, today)` for each member of `roots` that `is_dir()` (`today` is `datetime.date.today().isoformat()`), and print `snapshots: N roots saved in <root>/.codescout/s2-roots` or `snapshots: not saved (<n> roots could not be written)`.
  - In the row loop, replace the line that tests `home in roots` by `cls = root_class(home, root, roots, load_snapshot(root, home))` (cache the snapshot per `home` in a dict), update `stats[cls]` (`rows += 1`, `pairs.add(pair)`, `deliveries += count_deliveries(dj)`), and set `r = None` for `live` and `snapshot`, `"gone worktree without a snapshot"` for `unjudged`, `"another or gone project root"` for `other`. A row with no `project_root` is class `live` for the checkout, counted in `stats["live"]`.
  - For a `snapshot` root, fill `by_root[home]` from `snapshot["anchors"]` instead of `load_entries(home)`, and preload `_CREATED[(home, box, key)]` from `snapshot["created"]` so `created_day` answers from it.
  - Print `roots_line(stats)` right after the existing `left out` line, and, for each `snapshot` root used, one line `snapshot used: <home> taken <taken>`.

- [ ] **Step 4: Run** the same command. Expected: all pass. Then run `python3 ./scripts/python-tests.py --lane light`. Expected: exit 0.

- [ ] **Step 5: Commit** both files with `feat(measure): S2 judges a gone worktree from its snapshot and prints the rows of every root class`.

### Task 3: Docs, first snapshot, and the reading record

**Files:**
- Modify: `docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py` (module docstring)
- Modify: `docs/superpowers/specs/2026-12-09-s2-measure-keeps-the-rows-of-gone-worktrees-design.md` (class count)
- Modify (box entry): `knowledge/debug` entry `2026-11-24-measure-what-the-anchored-entries-engine-delivers-by-session`
- Modify (box entry): `runtime/residuals` entry `2026-12-08-validation-backlog-stage-4b-hard-task-eval-non-codescout-box`

- [ ] **Step 1: Docstring.** Replace the paragraph that says a row of another project or a gone worktree "is left out" with the four classes, the snapshot path, and the sentence that a gone worktree that never had a snapshot is counted as `unjudged` and left out.
- [ ] **Step 2: Design doc.** In Goals 1 and Constraints, say four classes (the fourth, `other`, keeps today's text because a gone root outside the repository path cannot be shown to be ours). Add: the roots line counts only rows of binaries that pass the engine check.
- [ ] **Step 3: Recipe entry.** Add to the `knowledge/debug` recipe, with `codescout box knowledge/debug edit ... --old/--new`, a "Blind spots" paragraph: a gone worktree is judged from its last snapshot or counted as unjudged; the roots line gives rows, pairs and deliveries per class; every reading is written as a dated paragraph in the record of its gate, with the roots line copied.
- [ ] **Step 4: First snapshot of MRV-poc.** Run `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py /home/marius/work/stefanini/southpole/MRV-poc` and check that `snapshots: N roots saved` appears and `git -C /home/marius/work/stefanini/southpole/MRV-poc status --short` shows no new path. Expected: the `unjudged` class holds the rows of the worktrees already gone (the 2026-12-09 verification counted 10,414 rows of gone roots, of all binaries).
- [ ] **Step 5: Record.** Append to the Gate 2 record (`runtime/residuals` entry above) a dated paragraph with the roots line of Step 4, and say that the Gate 2 rule is unchanged and whether to count the `unjudged` deliveries is the operator's ruling.
- [ ] **Step 6: Gate and commit.** Run `./scripts/gate.sh` with `run_command(run_in_background=true)` and end the turn; the companion hook wakes the session. After a green gate, commit the script, the design doc and the box entries with pathspecs (`docs(measure): ...`).
