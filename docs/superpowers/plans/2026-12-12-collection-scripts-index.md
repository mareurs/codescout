# Collection scripts index Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A collection that holds non-verb scripts keeps a hand-written `scripts/index.md`; `codescout box <key> check` reports drift between it and the folder, and the open view points to it.

**Architecture:** One new module, `src/cli/boxes/script_index.rs`, holds the pure rules (which files are scripts, which names an index lists) and the findings. `check.rs` adds one `Findings` list and renders it; `open.rs` prints one line. Verbs (`.py` directly in `scripts/`) are untouched.

**Tech Stack:** Rust (`src/cli/boxes/`), `tempfile` tests as in `check.rs` and `open.rs`, markdown docs.

**Spec:** `docs/superpowers/specs/2026-12-12-collection-scripts-index-design.md`

## Global Constraints

- A `.py` file directly in `scripts/` stays a verb. The index lists non-verbs only.
- A script for `check` is a regular file directly in `scripts/` with extension `.ts`, `.js`, `.mjs`, `.cjs` or `.sh` (ASCII case ignored). Subfolders, `index.md`, tool caches and other files are not scripts.
- A collection with no non-verb script and no `scripts/index.md` gets no new finding or line.
- The index line form is ``- `name.ext`: what it does. Run: `<command>`.``
- Root ledger and box-level `scripts/` are out of scope.
- Text in prompts and docs states the current situation, with no history (`src/prompts/README.md`).

## Review Focus

- `index.md` is unreadable or not UTF-8: one finding that names the file, no panic, no per-script findings.
- Index lines end in CRLF: names still parse.
- `scripts/` holds only `.py` verbs, `tests/` and a data file such as `schema.json`, and no index: no finding.
- An index line names `sub/run.sh` that exists: no finding. A line names `../x.sh`: reported as missing, nothing outside `scripts/` is read.
- A file `Run.SH` counts as a script.

---

### Task 1: The rules in `script_index.rs`

**Files:**
- Create: `src/cli/boxes/script_index.rs`
- Modify: `src/cli/boxes/mod.rs` (add `mod script_index;` beside `mod scratch;`)
- Modify: `src/cli/boxes/names.rs` only if `scripts_dir`, `scripts_rel` or `is_root_ledger` is private: make it `pub(super)`.

**Interfaces:**
- Produces:
  - `pub const INDEX: &str = "index.md";`
  - `pub fn scripts_in(dir: &Path) -> Vec<String>`: file names of the scripts directly in `dir`, sorted.
  - `pub fn listed(text: &str) -> Vec<String>`: the names of the lines of the index form, in order. A line counts when it starts (after trim) with ``- ` ``; the name runs to the next backtick.
  - `pub fn summary(root: &Path, address: &Address) -> Option<(String, usize)>`: repo-relative path of `scripts/index.md` and the count of `listed` names, when the file exists and is readable.
  - `pub fn problems(root: &Path, address: &Address) -> Vec<String>`: the findings; empty for the root ledger.

- [ ] **Step 1: Write failing tests** in a `tests` module of `script_index.rs`, with a helper that makes a tempdir with `docs/boxes/l/l/scripts/` and an `Address` for `l/l`. Names and assertions:
  - `scripts_in_takes_the_five_extensions_and_leaves_the_rest`: folder with `a.ts b.js c.mjs d.cjs e.sh F.SH x.py schema.json index.md`, `tests/t.sh`, `__pycache__/y.sh` gives `["F.SH","a.ts","b.js","c.mjs","d.cjs","e.sh"]`.
  - `listed_reads_the_index_form_with_crlf`: text `"# Index\r\n- `a.ts`: does a. Run: `node a.ts`.\r\nprose\r\n- `sub/b.sh`: b.\r\n"` gives `["a.ts","sub/b.sh"]`.
  - `a_script_without_a_line_is_a_problem`: `a.ts` present, index lists nothing: one problem that contains `docs/boxes/l/l/scripts/a.ts` and `scripts/index.md`.
  - `a_line_for_a_missing_file_is_a_problem`: index lists `gone.sh`: one problem that contains `gone.sh`.
  - `scripts_and_no_index_is_one_problem`: `a.ts` and `b.sh`, no index: exactly one problem, containing `no scripts/index.md`.
  - `only_verbs_tests_and_data_is_clean`: `fix.py`, `tests/test_fix.py`, `schema.json`, no index: `problems` is empty and `summary` is `None`.
  - `an_index_may_name_a_file_in_a_subfolder`: `sub/run.sh` exists and is listed: no problem. A line ``../x.sh`` gives a problem (missing).
  - `an_unreadable_index_is_one_problem`: `index.md` holds bytes `[0xff, 0xfe]`: one problem that names `docs/boxes/l/l/scripts/index.md`, and `a.ts` gets no second finding.
  - `summary_counts_the_listed_names`: two lines give `(".../scripts/index.md", 2)`.

- [ ] **Step 2: Run** `cargo test --lib script_index` (background, `run_in_background=true`). Expected: compile error, then FAIL.

- [ ] **Step 3: Implement** the four functions. `scripts_in` follows `names::scripts_in`: `read_dir`, regular files only (`metadata().is_file()`), UTF-8 names, no recursion. `problems`: a missing file is `!dir.join(name).is_file()` after refusing any name that has a `..` component (report it as missing). Wording of each finding is yours; each starts with the repo-relative path it concerns and ends with the one action that fixes it. The three cases: script with no line, line with no file, scripts with no index (one finding, not one per script).

- [ ] **Step 4: Run** the same command. Expected: all nine pass.

- [ ] **Step 5: Commit**

```bash
git add src/cli/boxes/script_index.rs src/cli/boxes/mod.rs src/cli/boxes/names.rs
git commit -m "feat(box): the rules of a collection scripts index (which files are scripts, what an index lists)"
```

### Task 2: `check` reports the drift

**Files:**
- Modify: `src/cli/boxes/check.rs`
- Test: same file, `tests` module (uses `Repo`).

**Interfaces:**
- Consumes: `script_index::problems(root, &loaded.address) -> Vec<String>`.
- Produces: `Findings.scripts_index: Vec<String>`; rendered under the label `scripts index`.

- [ ] **Step 1: Write failing tests** in `check.rs` `tests`:
  - `a_script_without_an_index_line_is_a_finding`: `r.write("docs/boxes/l/l/scripts/a.ts", "x")`, `r.write(".../scripts/index.md", "# Index\n")`; `findings(r.0.path(), "l")` has `scripts_index.len() == 1`, `!f.is_empty()`, and `render_text` contains `scripts index (1):`.
  - `a_collection_without_scripts_has_no_scripts_index_finding`: default `Repo::new()`: `scripts_index` empty, text contains `no findings.`.
  - `an_index_that_matches_the_folder_is_clean`: `a.ts` plus ``- `a.ts`: does a. Run: `node a.ts`.`` gives `no findings.`.

- [ ] **Step 2: Run** `cargo test --lib check::tests::a_script`, then the other two names. Expected: compile error on the missing field.

- [ ] **Step 3: Implement.** Add `pub scripts_index: Vec<String>` to `Findings` (doc line: the drift between `scripts/index.md` and the non-verb scripts of the collection). Add `&& self.scripts_index.is_empty()` to `Findings::is_empty`. Fill it in `findings()` from `script_index::problems`. Add `("scripts index", &f.scripts_index)` to the `own` array in `render_text`, after `"hidden by a box verb"`. Update the `Scope:` text of `findings()` only if it would now be untrue (it names "this collection folder and the names of the box's scripts"; leave it if still true).

- [ ] **Step 4: Run** `cargo test --lib boxes::check`. Expected: all pass, including the existing ones.

- [ ] **Step 5: Commit** `feat(box): check reports a scripts index that drifts from its folder`.

### Task 3: The open view points to the index

**Files:**
- Modify: `src/cli/boxes/open.rs`
- Test: same file, `tests` module (`carded`, `card_of`, `card_json` as in `a_script_with_a_natural_verb_name_is_listed_as_shadowed`).

**Interfaces:**
- Consumes: `script_index::summary(root, &loaded.address) -> Option<(String, usize)>`.
- Produces: text line `scripts: <n> listed in <path>` after the `own verbs` block (and after `shadowed scripts`), and JSON `"scripts_index": {"path": <path>, "count": <n>}`; both absent when `summary` is `None`.

- [ ] **Step 1: Write failing tests:** `an_index_is_pointed_to_in_the_open_view`: with `scripts/index.md` holding two index lines, `card_of(&d, false)` contains `scripts: 2 listed in docs/boxes/bugs/bugs/scripts/index.md\n`, and `card_json(..)["scripts_index"]["count"] == 2`. `a_collection_without_an_index_prints_no_scripts_line`: output has no `scripts: ` line and `card_json(..).get("scripts_index").is_none()`.

- [ ] **Step 2: Run** `cargo test --lib open::tests::an_index`. Expected: FAIL.

- [ ] **Step 3: Implement** in `open()`: call `summary` once near `own_verbs`; print the line right after `shadowed scripts, never run`; add the JSON key inside the `if json` block.

- [ ] **Step 4: Run** `cargo test --lib boxes::open`. Expected: pass.

- [ ] **Step 5: Commit** `feat(box): the open view names the scripts index of a collection`.

### Task 4: Rule text, spec correction, gate

**Files:**
- Modify: `.codescout/harness.md` ("Add a verb", step 1, and "Making a box")
- Modify: `docs/superpowers/specs/2026-12-12-collection-scripts-index-design.md`
- Modify: the ADR idea entry `docs/boxes/knowledge/horizon/2026-11-24-a-box-carries-helper-scripts-that-are-not-verbs-a-readme.md` (its `## Closed` section, by heading)
- Test: `src/cli/boxes/templates.rs` `tests`

**Steps:**

- [ ] **Step 1: Pin the copy.** Add `a_bundle_scripts_index_is_copied_by_box_new_like_any_file_of_scripts`: a bundle folder with `readme.md` and `scripts/index.md` and `scripts/run.sh`; `read_bundle` returns files `scripts/index.md` and `scripts/run.sh` (`template.files[*].rel`). Run `cargo test --lib templates::tests::a_bundle_scripts_index`. Expected: PASS at once (`list_bundle` puts them in `others`); it guards the behaviour the spec relies on.

- [ ] **Step 2: Correct the spec.** In the Design section, replace the `box new` paragraph with: a template that ships non-verb scripts ships its own `scripts/index.md`, and `box new` copies it like any file of `scripts/`; the binary adds no stub. Remove "the index stub text" from "Left to the builder". In "Design", replace "(one sentence in the template readme and in the ADR entry)" with "(one sentence in `.codescout/harness.md` and in the ADR entry)", because built-in templates ship no scripts.

- [ ] **Step 3: Write the rule** in `.codescout/harness.md`, step 1 of "Add a verb", after the sentence on `scripts/` holding any file: a script that the whole collection keeps and reruns, and is not a verb (`.ts`, `.sh`, ...), lives in `scripts/` with one line each in `scripts/index.md` (``- `name.ext`: what it does. Run: `<command>`.``), and the collection readme names the index; a script made for one entry lives in `files/<entry-key>/`; `check` reports an index that drifts. Add the same one sentence to the `## Closed` section of the ADR idea entry through `edit_file` by heading.

- [ ] **Step 4: Prompt surfaces.** Run `grep -rn "scripts/" src/prompts .codescout/system-prompt.md` and, if any text states what `scripts/` may hold or what the open view lists, update it in this commit (`src/prompts/README.md`).

- [ ] **Step 5: Run the gate** `./scripts/gate.sh` with `run_in_background=true`; end the turn and wait for the wake. Expected: green.

- [ ] **Step 6: Commit** `docs(box): the rule for a collection scripts index; the spec follows the code`.

- [ ] **Step 7: Notice.** After the commit, send `post_notice` to the `consumer` session: `scripts/index.md` is supported; fill it for `fury/measures` (11 scripts: the readme `## Scripts` list becomes the index; the two `.py` pilots stay verbs and are not listed) and close the idea entry.
