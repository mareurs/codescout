---
kind: entry
status: open
title: The box-layout skill's layout-box template copies a record verb that imports subprocess, so codescout/layout cannot be committed here without failing the write-door guard
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
severity: med
status_since: 2026-12-13
anchors:
- tests/test_box_verbs_write_only_through_the_door.py sha256:ef0e260c1c30640fa10617b7e8bbf8b848ee858ae22270f8ec595992218073de
---

**Summary:** Step 7 of the `codescout-companion:box-layout` skill makes `codescout/layout` with `codescout box new <skill dir>/layout-box`. The template copies `scripts/record.py`, which imports `subprocess` and runs `git rev-parse --path-format=absolute --git-common-dir`. This repository's `tests/test_box_verbs_write_only_through_the_door.py` flags any use of `subprocess` in a box verb, so the collection cannot be committed without failing the gate's Python lane. Every box-layout run in this repository stops at step 7.

**Symptom:** `python3 -m pytest -q docs/boxes/codescout/layout/scripts/tests tests/test_box_verbs_write_only_through_the_door.py` right after `box new`:
```
FAILED tests/test_box_verbs_write_only_through_the_door.py::test_no_verb_opens_a_file_for_writing
{'/home/marius/work/claude/codescout/docs/boxes/codescout/layout/scripts/record.py': ['38: import subprocess', '82: subprocess.run', ...
1 failed, 74 passed
```

**Reproduction:** codescout HEAD eecc1cfcb; claude-plugins `ecc1aca5` (last change of `codescout-companion/skills/box-layout/layout-box/scripts/record.py`, 2026-12-10).
1. `codescout box new /home/marius/work/claude/claude-plugins/codescout-companion/skills/box-layout/layout-box --title "Layout proposals"`
2. Run the pytest line above.

**Root cause:** `record.py:82` calls `subprocess.run(["git", "-C", root, "rev-parse", ...])` to find the main checkout of a linked worktree. The `codescout` helper module offers read-only git answers (`codescout.git.patch_id`, `codescout.git.branch`) but no git common dir, so the template had no allowed way.

**Evidence:** found while running box-layout for the plan [[2026-12-13-box-layout-2026-12-13]]. The made files were removed uncommitted; the plan's two rows are recorded nowhere in `codescout/layout`.

**Fix:** either the helper gains a read-only `codescout.git.common_dir()` (or the verb environment names the main checkout) and `record.py` uses it, or the guard admits read-only git. The first keeps the guard's rule whole.

**Tests added:** none.

**Resume:** fix in claude-plugins (and the helper, if that route); then run box-layout step 7 for [[2026-12-13-box-layout-2026-12-13]]: make `codescout/layout` and `record` its two rows (`mv:system/debug`, `new:… system/recipes`, both approved, done).
