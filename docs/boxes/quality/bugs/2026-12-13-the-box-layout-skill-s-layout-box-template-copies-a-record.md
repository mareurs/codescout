---
kind: entry
status: fixed
title: 'The box-layout skill needs a rewrite: it knows five boxes, no target makes a box, no template contract, and its layout-box record verb fails the write-door guard'
anchors:
- tests/test_box_verbs_write_only_through_the_door.py sha256:ef0e260c1c30640fa10617b7e8bbf8b848ee858ae22270f8ec595992218073de
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:title codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> fixed codescout:581c036b-ff07-4884-b1bc-581260ce2bc0'
severity: med
status_since: 2026-12-13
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

## Refactor or rewrite (operator, 2026-12-13)

The operator, 2026-12-13: the skill needs a refactor or a rewrite, because codescout gained features the skill does not know. The `record.py` fix above is one item of that work, not the whole of it. Gaps read on 2026-12-13 against codescout `17fb45cce` and claude-plugins `bb944e9d` (the skill's last change, 2026-12-11), each met in the run of [[2026-12-13-box-layout-2026-12-13]]:

1. **Only five boxes.** `SKILL.md:82`: "A `mv:` or `new:` row names one of the five boxes", and `references/execute.md` "The five box rules" holds only `DEFAULT_BOXES`. This repository now has seven: `context-engineering` and `system` beside the five. The plan's row `mv:system/debug` broke that rule, and nothing in the skill says how to judge a row for a box outside the five.
2. **No target that makes a box.** The target grammar (`<box>/<collection>`, `new:`, `mv:`, `archive`, `no-box`, `summary:`) makes collections, not boxes. `codescout box mv knowledge/debug system/debug --apply` made the `system` box with a generated readme stub; its rule (the `summary` and the "What goes where" section) was written by hand, outside any plan row.
3. **A template adapted from another project.** The skill names a template only if `codescout box new` or a skill folder lists it (Rules). The run adapted the consumer's `docs/boxes/system/recipes` readme into a folder of its own. `box new` then refused it twice, one problem per call: `kind` and `title` are not allowed in a template, and `summary` is required ([[2026-12-13-box-new-reports-one-problem-of-a-template-folder-per-call-so]]). The skill says none of this.
4. **The verb rules of this repository.** `record.py` is the bug above. `check.py:105` opens a file to read, which the guard passes. The skill's own tests (`box-layout.test.sh`, `layout-fixture.test.sh`, `layout-box/scripts/tests/`) never run the copied verbs under the target repository's guard.
5. **Not checked:** whether the copied `scripts/` folder needs a scripts index under the rules of `c36790e5c` and `d7ea3a70d` (2026-12-12, "check reports a scripts index that drifts from its folder"), newer than the skill.

**Rewrite scope, to decide:** the five-box table becomes "the boxes `codescout box --json` lists, each with its `summary`"; a `box:<name>` target (or `mv:`/`new:` to a new box) whose row carries the new box's rule; a template-adaptation step that states the template contract; and the template's verbs tested under the codescout guard in the skill's own suite.


**Resume:** decide the rewrite scope above with the operator; fix `record.py` within it, in claude-plugins (and the helper, if that route); then run box-layout step 7 for [[2026-12-13-box-layout-2026-12-13]]: make `codescout/layout` and `record` its two rows (`mv:system/debug`, `new:… system/recipes`, both approved, done).

## Closed

Fixed in claude-plugins, merged to main as a4c3af60 (record.py fix 0f794fad; rewrite around "the layout is what codescout box --json lists", boxes.md, layout_changes.py). Operator OK to close: 2026-12-14.

Verified at the bytes on a clean clone of codescout (2ac5c1d50): `codescout box new <claude-plugins>/codescout-companion/skills/box-layout/layout-box` then the reproduction line of this bug gives `81 passed` (was `1 failed, 74 passed`); the made `record.py` has 0 uses of `subprocess`. The five gaps: (1) a row may name any box; (2) a row into a box not in boxes[] writes its rule (boxes.md "A row to a new box"); (3) the template contract is written whole (boxes.md "Templates"); (4) the suite runs this repository's scan() over every box template; (5) the survey runs `codescout box <address> check --json` for scripts_index.

The skill text is live after release.sh; a session that loads the installed cache before that still runs the old skill.

Not done by this fix: the Resume line (run box-layout step 7 for [[2026-12-13-box-layout-2026-12-13]]: make codescout/layout and record its two rows) is a separate run in this repository.
