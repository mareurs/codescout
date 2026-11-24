# Sprint box Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A repository box template `sprint` (one box per plan implementation) with a read-only verb `sweep` that lists what is still open and prints the command that places each entry.

**Architecture:** A template bundle under `.codescout/box/templates/sprint/` holds the readme, the verb `sweep.py` and its test. `sweep` runs `codescout box <key> list --json` through the helper `codescout.run`, groups the open entries by kind and prints one command line per entry. It writes nothing. The Python gate collects the bundle's test through a one-line change to `scripts/python-tests.py`.

**Tech Stack:** Python 3 (box verbs, pytest with `--import-mode=importlib`), the `codescout` helper module (`src/cli/py/codescout.py`), Markdown templates.

**Spec:** `docs/superpowers/specs/2026-11-24-sprint-box-design.md` (approved 2026-11-24).

## Global Constraints

- Write every document, comment and message in English.
- A verb writes only through `codescout.doc.*` and the helper's `box.add|now|edit|close`. `sweep` writes nothing at all: its fake in the test has no write method, so a write fails the test.
- A verb refuses with `NOT DONE — <reason>` on stdout and exit code 2 (the `REFUSAL` convention of `frictions/recent.py`).
- The template is a folder: `.codescout/box/templates/sprint/{readme.md, sweep.py, tests/test_sweep.py}`. `key-space.toml` already excludes `.codescout/box/templates`.
- The test loads its verb by path at `Path(__file__).resolve().parent.parent / "sweep.py"` and starts no binary.
- `promote` needs the source readme to declare `promoted: terminal`; the sprint readme does.
- Work in a linked worktree (`.worktrees/sprint-box-20261124`), run targeted tests there, run `./scripts/gate.sh` once at integration, commit by explicit pathspec.

## Review Focus

- A title with a quote, `;`, `#` or a newline must not turn the printed line into a different command: the title appears only after ` # `, with whitespace folded to single spaces (Task 2, `test_a_title_cannot_change_the_command`).
- Fifty open entries print fifty command lines plus the headers, and nothing else (Task 2, `test_the_output_has_one_command_line_per_entry`).
- A `list --json` answer with no `entries` list is refused, not read as "nothing open" (Task 2, `test_an_answer_without_entries_is_refused`).
- A destination box that refuses a promoted entry (a required field the `promote` verb cannot pass) must be found before the plan ends (Task 4).

---

### Task 1: The Python gate collects the tests of a template bundle

**Files:**
- Modify: `scripts/python-tests.py` (the `candidates` list, line 26-27)
- Test: `tests/test_python_runner.py`

**Interfaces:**
- Produces: the light lane collects `.codescout/box/templates/<name>/tests/test_*.py`, with the same `--import-mode=importlib`.

- [ ] **Step 1: Write the failing test** `test_the_light_lane_collects_a_test_inside_a_template_bundle` in `tests/test_python_runner.py`, after `test_the_light_lane_collects_a_test_inside_a_box`, built the same way: write `.codescout/box/templates/sprint/tests/test_sweep.py` whose test appends the folder name to `ran.txt`; run the runner with the `project` fixture; assert `".codescout/box/templates/sprint/tests/test_sweep.py" in result.stdout` and that `ran.txt` lists it.
- [ ] **Step 2: Run it and see it fail**
  Run: `python3 -m pytest --import-mode=importlib tests/test_python_runner.py -k template_bundle -q`
  Expected: FAIL on the `in result.stdout` assertion.
- [ ] **Step 3: Add the glob** `*(root / ".codescout" / "box" / "templates").glob("*/tests/test_*.py")` to `candidates` in `scripts/python-tests.py`, and extend the comment above it to name the bundle path.
- [ ] **Step 4: Run the whole file**
  Run: `python3 -m pytest --import-mode=importlib tests/test_python_runner.py -q`
  Expected: all pass.
- [ ] **Step 5: Commit** `scripts/python-tests.py tests/test_python_runner.py` with `fix(gate): the Python lane collects the tests of a box template bundle`.

---

### Task 2: The `sprint` template and the `sweep` verb

**Files:**
- Create: `.codescout/box/templates/sprint/readme.md`
- Create: `.codescout/box/templates/sprint/sweep.py`
- Create: `.codescout/box/templates/sprint/tests/test_sweep.py`

**Interfaces:**
- Consumes: Task 1 (the gate runs the test). `codescout.run(*argv)` returns the parsed JSON of `codescout <argv>`; `codescout.box.key()` returns the box key; `codescout.CodescoutError` is raised on a failed call. `codescout box <key> list --json` answers `{"entries": [{"key", "status", "title", "kind", "path", "archived", "tags"}, ...]}`.
- Produces in `sweep.py`:
  - `REFUSAL = "NOT DONE — "`
  - `GROUPS: tuple[str, ...] = ("decision", "invariant", "lesson", "residual", "bug", "note")`, the print order.
  - `def command_for(kind: str, key: str) -> str | None` — the command after `codescout box <box> `, or `None` for a kind without a destination.
  - `def sweep_lines(box: str, entries: list[dict]) -> list[str]` — pure; the lines to print.
  - `def main(argv=None) -> int` — 0, or 2 after printing a refusal.

**The table** (exact, `command_for(kind, key)` with `key` quoted by `shlex.quote`):

| kind | command |
|---|---|
| `decision` | `promote <key> --to adr --kind decision` |
| `invariant` | `promote <key> --to laws --kind law` |
| `lesson` | `promote <key> --to-file .codescout/memories/TOPIC.md` |
| `residual` | `promote <key> --to residuals --kind residual` |
| `bug` | `promote <key> --to bugs --kind bug` |
| `note` | `close <key> done` |

**The output** (`sweep_lines`): only entries with `status == "open"` count.
- None open: one line, `nothing open in <box>; run: codescout box <box> end`.
- Otherwise: the line `<n> open in <box>:`, then for each kind present, in `GROUPS` order, the line `<kind> (<count>)` and one line per entry `  codescout box <box> <command>  # <title>`; kinds outside `GROUPS` come last, in order of appearance, with the line `  # <title> (kind <kind>: sweep.py has no destination for it)`. A `lesson` group header reads `lesson (<count>) — replace TOPIC with the memory file`.
- `<title>` is the title with every run of whitespace folded to one space.

- [ ] **Step 1: Write `readme.md`** with this frontmatter and a body that states the six kinds and where each ends (the table of the spec), the statuses, `sweep` and the closing task:

```yaml
---
lifetime: stream
singleton: false
summary: the log of one plan's implementation; ends when every entry is terminal
version: 1
entry_kinds:
- note
- decision
- invariant
- lesson
- residual
- bug
statuses:
  open: open
  done: terminal
  promoted: terminal
  dropped: terminal
initial_status: open
key_style: dated
exit_when: every entry is terminal
commit: new-entries
hot_cap: 12
stale_after: 30d
---
```

- [ ] **Step 2: Write the failing tests** in `tests/test_sweep.py`. A fake `codescout` module goes into `sys.modules` before the verb loads; its `run` returns a prepared dict and records its argv, its `box.key()` returns `"plan-x"`, and it has no write method. Tests:
  - `test_each_kind_gets_its_destination`, parametrized over the six rows of the table: one open entry of the kind with key `2026-11-24-e` and title `T`; assert the exact line `  codescout box plan-x <command>  # T`.
  - `test_the_groups_print_in_a_fixed_order`: one entry of each kind, given in reverse; assert the headers appear as `decision`, `invariant`, `lesson`, `residual`, `bug`, `note`.
  - `test_nothing_open_prints_the_end_command`: no entries, and one entry with status `done`; assert `["nothing open in plan-x; run: codescout box plan-x end"]`.
  - `test_an_unknown_kind_is_listed_without_a_suggestion`: kind `idea`; assert the line `  # T (kind idea: sweep.py has no destination for it)` and that no `codescout box` command is printed for it.
  - `test_a_title_cannot_change_the_command`: title `x'; rm -rf y # z\nnext`; assert the line ends with `  # x'; rm -rf y # z next` and holds exactly one newline-free command before the first `  # `.
  - `test_the_output_has_one_command_line_per_entry`: 50 `note` entries; assert 50 lines that start with `  codescout box plan-x close`, and `len(lines) == 50 + 2` (the count line and the group header).
  - `test_an_answer_without_entries_is_refused`: `run` returns `{}`; `main([])` returns 2 and prints a line that starts with `NOT DONE — `.
  - `test_a_failed_list_is_refused`: `run` raises the fake `CodescoutError`; `main([])` returns 2 with the same prefix.
  - `test_the_verb_lists_through_the_core_and_writes_nothing`: assert the recorded argv is `("box", "plan-x", "list", "--json")`.
- [ ] **Step 3: Run the tests and see them fail**
  Run: `python3 -m pytest --import-mode=importlib .codescout/box/templates/sprint/tests/test_sweep.py -q`
  Expected: collection error or failures, because `sweep.py` does not exist.
- [ ] **Step 4: Write `sweep.py`** to the signatures above. It starts with a module docstring in the style of `frictions/recent.py` (usage line, output, the refusal). `main` reads `codescout.run("box", box, "list", "--json")` and refuses when the answer is not a dict with a list under `entries`.
- [ ] **Step 5: Run the tests and see them pass**
  Run: `python3 -m pytest --import-mode=importlib .codescout/box/templates/sprint/tests/test_sweep.py -q`
  Expected: all pass.
- [ ] **Step 6: Mutate once.** Change `"adr"` to `"adrs"` in the table, run the file, and see `test_each_kind_gets_its_destination` fail on the `decision` row; revert.
- [ ] **Step 7: Make a box from the folder in a scratch repository** and read the answer.
  Run: `git init /tmp/sprint-scratch && codescout box new --project /tmp/sprint-scratch .codescout/box/templates/sprint plan-x --title "plan x"` (the path form, run from this worktree's root).
  Expected: the key and a commit line are printed, and `/tmp/sprint-scratch/.codescout/box/scripts/plan-x/sweep.py` exists. If the command refuses, record the refusal text in the Task 4 notes and fix the bundle, not the scratch repository.
- [ ] **Step 8: Commit** the three files with `feat(box): the sprint template with a read-only sweep verb`.

---

### Task 3: The convention, the taxonomy row and the spec correction

**Files:**
- Create: `docs/conventions/sprint-box.md`
- Modify: `docs/TAXONOMY.md` (a row in the main taxonomy table)
- Modify: `docs/superpowers/specs/2026-11-24-sprint-box-design.md` (the table and the `sweep` paragraph)

**Interfaces:**
- Consumes: the table and the output of Task 2.

- [ ] **Step 1: Write `docs/conventions/sprint-box.md`**, under 60 lines, that states:
  1. The controller makes the box when the plan starts: `codescout box new sprint <plan-slug> --title "<plan title>"` (a template of `.codescout/box/templates/<name>/` resolves by name, as `adr` does).
  2. Each subagent brief names the box key and says: file a `decision` when you choose between ways, a `deviation` as a `note`, an `invariant` when a rule must hold, a `lesson` when the code or a tool surprised you. One `codescout box <key> add` call each.
  3. The last task of every plan reads: run `codescout box <key> sweep`, run each command it prints (a `lesson` needs a memory file name), then run `codescout box <key> end` and its git lines.
  4. `recon` is unchanged: frictions and wins about a tool or a plan drift still go to `recon`.
  5. The result of Task 4 (which destinations accept a promoted entry as printed).
- [ ] **Step 2: Add the row** to the main table of `docs/TAXONOMY.md`: prefix `SPRINT (box key)`, lives in `docs/trackers/streams/<key>/`, captures plan-local decisions, invariants, lessons and notes, append `codescout box <key> add`, promotes to `adr`, `laws`, a memory file, `residuals`, `bugs` by `codescout box <key> sweep`.
- [ ] **Step 3: Correct the spec.** In its kind table, write the `--kind` value in the `invariant` row (`laws`, kind `law`). In the `sweep` paragraph, replace "and the git lines" with "`end` itself prints the git lines".
- [ ] **Step 4: Check** the documents resolve: `codescout box check`. Expected: no new problem.
- [ ] **Step 5: Commit** the three files with `docs(conventions): the sprint box, its taxonomy row, and two corrections to its spec`.

---

### Task 4: Which destinations accept a promoted entry

**Files:**
- Modify: `.codescout/box/templates/sprint/sweep.py` (the table, only if a destination refuses)
- Modify: `docs/conventions/sprint-box.md` (item 5)

**Interfaces:**
- Consumes: Tasks 2 and 3. `promote` files the entry through the destination's `add` with no `fields` (`src/cli/boxes/promote.rs:477`), so a destination whose readme requires a field may refuse it.

- [ ] **Step 1: In the scratch box of Task 2**, `add` one entry of each kind, then run the command that `sweep` prints for each. The destinations are the real boxes of a scratch copy of this repository (`git worktree add` a scratch branch of the worktree, so nothing is filed in the real boxes).
  Expected: for each kind, either a key printed and the entry `promoted`, or a refusal. Write the six outcomes, with the exact refusal text, in the Task 4 notes.
- [ ] **Step 2: For each refusal**, change the table row in `sweep.py` to print the destination's `add` form with the fields it asks for, followed by `close <key> promoted --text "Promoted to: <destination key>"`. Add one test per changed row with the exact new line.
- [ ] **Step 3: Run** `python3 -m pytest --import-mode=importlib .codescout/box/templates/sprint/tests/test_sweep.py -q`. Expected: all pass.
- [ ] **Step 4: Write item 5** of the convention with the six outcomes. Remove the scratch branch and `/tmp/sprint-scratch`.
- [ ] **Step 5: Run** `./scripts/gate.sh` in the worktree. Expected: every lane green. Then integrate to `experiments` by cherry-pick and record each fix as SHA plus `git patch-id --stable`.
- [ ] **Step 6: Commit** (if the table or the page changed) with `fix(box): sweep prints a command each destination accepts`.
