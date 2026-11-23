---
id: '0d2d01b11cb09c6d'
kind: plan
status: draft
title: 'Bugs box provenance verb: implementation plan'
---

# Bugs box provenance verb: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout box bugs provenance <entry> <sha>…` computes each patch-id and writes the `## Fix provenance` section of a bug entry.

**Architecture:** A read-only `git` namespace joins the helper module `src/cli/py/codescout.py`, because a verb under `.codescout/scripts/` may not import `subprocess`. The verb `.codescout/scripts/bugs/provenance.py` resolves the entry, builds the section and writes it with `codescout.box.edit`. One doc line of the bugs readme names the verb.

**Tech Stack:** Python 3 (the helper and the verb), pytest, git. No Rust change.

**Spec:** `docs/superpowers/specs/2026-11-23-bugs-box-provenance-verb-design.md`

## Global Constraints

- A script under `.codescout/scripts/` opens no file for writing and imports no `subprocess` (`tests/test_box_verbs_write_only_through_the_door.py`).
- A refusal prints `NOT DONE — <reason>` on stdout and exits 2, and writes nothing.
- The section shape is `- **SHA:** `<40 hex>` (`<branch>`)` then `- **patch-id:** `<40 hex>``, the two prefixes `structured_fix_pointers` reads (`src/librarian/tools/doctor.rs`). Pairs keep the order of the arguments.
- Every verb has a test file `tests/test_box_<key>_<verb>.py`.
- The helper is embedded with `include_str!`: a live check of Task 1 needs `./scripts/rb.sh`.
- Commit each finished task at once, by pathspec. The gate (`./scripts/gate.sh`) runs once before the work is called done.
- Text of the repository is English.

## Review Focus

1. A short SHA, `HEAD~1` or a branch name as the argument: the verb writes the full 40-hex SHA.
2. A merge commit or an empty commit (git prints no patch-id): refuse and name the SHA.
3. A body that quotes a `## Fix provenance` section inside a code fence: the verb ignores the quote and adds its own section.
4. A body without a final newline, or with trailing blank lines: exactly one blank line separates the old text from the new section.
5. The same SHA twice: one pair. A detached HEAD with no `--branch`: refuse and say to pass `--branch`.

---

### Task 1: The read-only `git` helper

**Files:**
- Modify: `src/cli/py/codescout.py` (a class `_Git`, and `git = _Git()` beside `doc = _Doc()` and `box = _Box()`)
- Test: `tests/test_py_helper_module.py`

**Interfaces:**
- Produces: `codescout.git.patch_id(sha: str) -> tuple[str, str]`, the full commit SHA and the 40-hex patch-id of `git show <sha> | git patch-id --stable`.
- Produces: `codescout.git.branch() -> str`, the current branch name.
- Both run `git` in `CODESCOUT_PROJECT` and raise `CodescoutError` (the class of the module) with a reason for a SHA that does not resolve to a commit, a commit with no patch-id, and a detached HEAD.

- [ ] **Step 1: Write the failing tests** in `tests/test_py_helper_module.py`, with a real repository in `tmp_path` (`git init`, two commits, `CODESCOUT_PROJECT` set to it by `monkeypatch`):
  - `test_git_patch_id_equals_git_patch_id_stable`: the id equals the first token of `git show <sha> | git patch-id --stable` run by the test; the SHA returned has 40 hex.
  - `test_git_patch_id_resolves_a_short_sha_and_a_revision`: `patch_id(sha[:8])` and `patch_id("HEAD")` return the same pair.
  - `test_git_patch_id_is_the_same_for_the_same_patch_on_another_commit`: a cherry-pick of commit B onto a second branch gives B's patch-id and another SHA.
  - `test_git_patch_id_raises_for_an_unknown_sha_and_for_a_merge`: the error text names the argument; a merge commit gives the "no patch-id" error.
  - `test_git_branch_names_the_branch_and_refuses_a_detached_head`: after `git checkout --detach`, the error says the HEAD is detached.
- [ ] **Step 2: Run** `python -m pytest tests/test_py_helper_module.py -k git_ -q`. Expected: the five tests FAIL (`AttributeError: module has no attribute 'git'`).
- [ ] **Step 3: Implement `_Git`** in `src/cli/py/codescout.py`. `patch_id` runs `git rev-parse --verify --quiet <sha>^{commit}`, then `git show <full> ` piped by hand into `git patch-id --stable` (two `subprocess.run` calls through `_execute`-style handling, not a shell). An empty output is the "no patch-id" error. `branch` runs `git symbolic-ref --short HEAD`. Add a line for each method to the module docstring list at the top of the file.
- [ ] **Step 4: Run** the same command. Expected: PASS. Then `python -m pytest tests/test_py_helper_module.py tests/test_box_verbs_write_only_through_the_door.py -q`. Expected: PASS.
- [ ] **Step 5: Commit** `tests/test_py_helper_module.py src/cli/py/codescout.py` with the message `feat(py-helper): codescout.git.patch_id and codescout.git.branch, read-only, so a box verb gets a patch-id without running git itself`.

### Task 2: The verb `provenance`

**Files:**
- Create: `.codescout/scripts/bugs/provenance.py` (the first docstring line is the description `codescout box bugs` prints)
- Test: `tests/test_box_bugs_provenance.py`

**Interfaces:**
- Consumes: `codescout.git.patch_id`, `codescout.git.branch` (Task 1); `codescout.doc.find_iter`, `codescout.doc.get(id=…, full=True)`, `codescout.box.edit(entry, old, new)`, `codescout.box.key()`, `codescout.box.dir()`.
- Produces: the command `codescout box bugs provenance <entry-key> <sha>… [--branch B]`. It prints the entry key and exits 0. `<entry-key>` is the exact key (the file stem) that `codescout box bugs list` prints.
- Produces: pure functions `provenance_section(pairs: list[tuple[str, str]], branch: str) -> str` and `plan_edit(body: str, section: str) -> tuple[str, str]`, the `old` and `new` for `box.edit`.

- [ ] **Step 1: Write the failing tests** in `tests/test_box_bugs_provenance.py`, loading the verb by path with a fake `codescout` module, as `tests/test_box_bugs_import.py` does (copy its `FakeCodescout` and `world` fixture and add `git`, `get` and `edit` recorders). Names and assertions:
  - `test_the_first_run_appends_the_section_after_the_last_line`: one `edit` call; `new` ends with the two bullets; exactly one blank line before `## Fix provenance` (Review Focus 4, with a body that has no final newline and one with three trailing blank lines).
  - `test_the_second_run_replaces_the_section`: a body that already holds the section gives an `edit` whose `old` is that section and whose result has one `## Fix provenance` heading.
  - `test_two_shas_give_two_pairs_in_the_order_given_and_the_same_sha_twice_gives_one`.
  - `test_a_quoted_section_inside_a_fence_is_left_alone`: the fenced lines are in neither `old` nor removed (Review Focus 3).
  - `test_the_section_is_read_back_by_the_two_prefixes_the_check_reads`: a test-local parser using the prefixes `- **SHA:**` and `- **patch-id:**` returns the pairs; a second assertion reads `src/librarian/tools/doctor.rs` and checks both prefix strings occur in `structured_fix_pointers`.
  - `test_a_refusal_prints_not_done_exits_2_and_never_calls_edit`, one case each: no SHA; an entry key no row has; an entry that is not a live bug entry; a SHA for which the helper raises; a merge commit; a detached HEAD with no `--branch` (Review Focus 2, 5).
  - `test_branch_flag_overrides_the_helper`.
- [ ] **Step 2: Run** `python -m pytest tests/test_box_bugs_provenance.py -q`. Expected: FAIL (the verb file does not exist).
- [ ] **Step 3: Implement the verb** in `.codescout/scripts/bugs/provenance.py`, in the style of `import.py` (`Refusal`, `main()` returning 2, `NOT DONE — `). `plan_edit` replaces the section, found as the `## Fix provenance` line outside a fence to the next `## ` line or the end; with no section, `old` is the shortest run of trailing whole lines that occurs once in the body, and `new` is that run plus one blank line plus the section. Before coding, run `codescout call doc '{"action":"get","id":"<id of a real bug entry>","full":true}'` and read how the entry kind and status appear, so the "live bug entry" check reads real fields, and write the fake of the test to the same shape.
- [ ] **Step 4: Run** `python -m pytest tests/test_box_bugs_provenance.py tests/test_box_verbs_have_tests.py tests/test_box_verbs_write_only_through_the_door.py -q`. Expected: PASS.
- [ ] **Step 5: Commit** both files with the message `feat(box): codescout box bugs provenance writes the fix pair of a bug entry from a SHA (patch-id from the git helper, one box.edit); friction 2026-11-22-closing-a-bugs-box-entry-takes-a-hand-made-script-patch-id`.

### Task 3: The readme line, the gate and the live check

**Files:**
- Modify: `docs/trackers/ledgers/bugs/readme.md` (section "How an entry ends": the parenthesis `(`git show <sha> | git patch-id --stable`)` becomes a pointer to the verb, at most +29 bytes)

- [ ] **Step 1: Edit** the parenthesis to `(`codescout box bugs provenance <entry> <sha>` writes both)`. Run `codescout box bugs check`. Expected: no readme-budget finding (the body stays under 2,000 bytes).
- [ ] **Step 2: Run** `./scripts/gate.sh` with `run_in_background=true` and wait for the wake. Expected: exit 0. Commit the readme at once: `docs(box): the bugs readme names the provenance verb`.
- [ ] **Step 3: Run** `./scripts/rb.sh` (background, wait for the wake). Then the live check on a bug entry that is already `fixed` and holds a section: `codescout box bugs provenance <key> <its sha>`. Expected: exit 0 and `git diff` shows no change of that body, or only the branch name. Then one append: a `fixed` bug entry with no section and a known fix commit. Read the written section back with `codescout box bugs show <key> --full`, and run `codescout box bugs check`. Expected: no finding.
- [ ] **Step 4: Report** the commit SHAs and patch-ids (`git show <sha> | git patch-id --stable`) and the live-check result to the operator. The operator decides the status of the friction entry.
