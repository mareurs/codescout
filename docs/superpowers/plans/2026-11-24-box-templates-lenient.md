# Box Template Bundles, Follow-up: two Lenient Decisions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout box new` stops being silent about two things an agent most likely means: a template folder that has no `readme.md` is listed as broken with its remedy, and a bare template name that no template has is read as the folder `./<name>` when that folder holds a `readme.md`, with one line that says so.

**Architecture:** `templates::load` lists a folder of `.codescout/box/templates/` that has no `readme.md` (or has `README.md`) as a broken entry that claims its name. `new::resolve` reads a bare name as the path `./<name>` only when no template, built-in or repository, good or broken, has that name, and the folder holds `readme.md`; the existing notes mechanism of the answer says so. No new surface: both decisions replace a refusal that said less.

**Tech Stack:** Rust (codescout CLI).

**Spec:** `docs/superpowers/specs/2026-11-24-box-template-bundles-design.md` (section "IRON LAW costs", the paragraph "Open question for the operator", which this change closes). Ruling of the operator on 2026-11-24: "alege tu"; the controller chose both, on IRON LAW 6 (lenient: do what the agent meant, and say in one line what you understood; refuse only what you cannot read or undo) and on the negative-result ADR (a negative result names the scope it examined).

## Global Constraints

- Every refusal names its remedy after a semicolon (the style of `src/cli/boxes/new.rs`); each reason is one line.
- Agent-facing text (refusal reasons, notes, `NEW_USAGE`, the `--help` of `box new`, `.codescout/harness.md`) states the current situation only, with no history ("formerly", "no longer", "now"), is short, and names a known pattern where one exists (IRON LAWS 4 and 7).
- A path is an argument that contains `/` or starts with `.`; that rule does not change. The new read of a bare name is a lenient fallback, not a second rule: a template with that name always wins, and a broken entry with that name always refuses.
- A folder of `.codescout/box/templates/` whose name starts with `.` is not a template and is never listed.
- Commit by pathspec in separate `git add` / `git diff --cached` / `git commit` calls.

## Review Focus

1. **A bare name that is also a template name:** `box new worklog k` in a folder that holds `worklog/readme.md` makes the built-in box; no note, no read of the folder. Test in Task 1.
2. **A bare name with a broken entry of that name:** a broken `recon/` in the templates folder, plus `./recon/readme.md` in the working directory: refused as broken, the folder in the working directory is not read. Test in Task 1.
3. **A bare name whose folder is itself a broken bundle** (a verb without its test): the refusal is the bundle's own reason and names the folder; it does not say "no template named". Test in Task 1.
4. **A folder without `readme.md` named like a built-in** (`.codescout/box/templates/worklog/` holding only a verb): `box new worklog k` refuses with the no-readme reason, as any broken folder claims its name. Test in Task 1.
5. **`README.md` in capitals, and a dot folder:** the first is broken with a rename remedy (skip the test on a case-insensitive filesystem); the second is never listed. Test in Task 1.

---

### Task 1: List a readme-less template folder, and read a bare folder name

**Files:**
- Modify: `src/cli/boxes/templates.rs` (`repo_entries` and the `Entry` enum, `load`), `src/cli/boxes/new.rs` (`resolve`, `by_name`, the notes of the answer, `NEW_USAGE`), `src/main.rs` (the `--help` text of `box new`, around line 254), `.codescout/harness.md` ("Making a box"), `docs/superpowers/specs/2026-11-24-box-template-bundles-design.md`.
- Test: the test modules of `templates.rs` and `new.rs`, and `tests/cli_box.rs`.

**Interfaces:**
- Consumes: `templates::load`, `templates::Loaded { templates, broken }`, `new::by_path(given, cwd, root, &loaded)`, the notes mechanism of `new::make` (`with_notes`, as `parse_args` notes use it).
- Produces: `Loaded.broken` gains entries `("<name>/", "<name>/ has no readme.md; add <name>/readme.md")` and `("<name>/", "<name>/ holds README.md, and the readme of a template is named readme.md; rename it")`; a broken entry claims its name as a broken folder does today. `resolve` returns the template and, when it read a bare name as `./<name>`, the note `read ./<name> as the template folder`.

- [ ] **Step 1: Write the failing tests**
  - `templates.rs`: `a_template_folder_without_a_readme_is_broken_and_claims_its_name` (a folder `notes/` with only `x.py`: `broken` holds `notes/` with the first reason above, and `notes` is not loaded); `a_template_folder_without_a_readme_removes_the_builtin_of_its_name` (`worklog/` holding only a verb: `worklog` is not in `templates`); `a_template_folder_with_readme_in_capitals_is_broken_with_the_rename_remedy` (skip when the filesystem is case-insensitive: detect by creating `A` and reading `a`); `a_dot_folder_of_the_templates_folder_is_never_listed`.
  - `tests/cli_box.rs`: `a_bare_name_that_no_template_has_is_read_as_the_folder_and_says_so` (cwd holds `recon/{readme.md, note.py, tests/test_note.py}`; `box new recon k --title T` exits 0, makes the same box as `box new ./recon k`, and the answer holds the line `note: read ./recon as the template folder`; the JSON answer carries the same text in its notes); `a_bare_name_that_a_template_has_is_the_template_and_says_nothing` (Review Focus 1); `a_bare_name_with_a_broken_entry_of_that_name_is_refused` (Review Focus 2); `a_bare_name_whose_folder_is_a_broken_bundle_gets_the_bundles_reason` (Review Focus 3); `box_new_of_a_name_with_no_template_and_no_folder_is_refused_as_before` (the reason and the list of templates are unchanged); and the Review Focus 4 case. Rewrite the test that pins the old hint (`; for the folder, give ./recon`): it pins the new read.

- [ ] **Step 2: Run them to see them fail**
Run: `scripts/with-slot.sh cargo test --no-default-features --lib -- boxes::templates` and `scripts/with-slot.sh cargo test --no-default-features --test cli_box -- bare_name template_folder`
Expected: the new tests FAIL.

- [ ] **Step 3: Implement.** In `templates.rs`, `repo_entries` lists every folder of the templates folder whose name does not start with `.`: with `readme.md` as an `Entry::Folder`, with `README.md` or without any readme as a broken entry with the reasons of the Interfaces block (name an `Entry` variant for it). In `new.rs`, `resolve` reads `given` as the path `./<given>` (through `by_path`) only when `given` is not a path, no template and no broken entry has that name, and `cwd/<given>/readme.md` is a file; it returns the note. The note joins the notes of the answer, in text and JSON. Remove the old hint branch of `by_name`.

- [ ] **Step 4: Update the agent-facing text, in the same commit.** `NEW_USAGE`: one clause that says a name no template has is read as the folder `./<name>` when it holds `readme.md`. `src/main.rs` (the `--help` of `box new`): the path form, the bare folder, and that `box new` copies the verbs and their tests of the template. `.codescout/harness.md` "Making a box": the same one clause; and line 34's sentence about a `<name>.md` file also says that a good folder of the same name stays the template. The spec: replace the paragraph "Open question for the operator" by the two decisions, and update laws 2 and 6 of "IRON LAW costs" (law 2: a bare folder name is read as the folder and the answer says so; law 6: a template folder without `readme.md` is now listed as broken, so the cost in (b) is gone).

- [ ] **Step 5: Run the tests**
Run: `scripts/with-slot.sh cargo test --no-default-features --lib -- boxes::` , `scripts/with-slot.sh cargo test --no-default-features --lib -- prompts::` and `scripts/with-slot.sh cargo test --no-default-features --test cli_box`
Expected: all PASS.

- [ ] **Step 6: Commit**

```bash
git add src/cli/boxes/templates.rs src/cli/boxes/new.rs src/main.rs tests/cli_box.rs .codescout/harness.md docs/superpowers/specs/2026-11-24-box-template-bundles-design.md
git diff --cached --name-only
git commit -m "feat(boxes): box new lists a template folder with no readme as broken and reads a bare folder name as the folder" -- src/cli/boxes/templates.rs src/cli/boxes/new.rs src/main.rs tests/cli_box.rs .codescout/harness.md docs/superpowers/specs/2026-11-24-box-template-bundles-design.md
```
