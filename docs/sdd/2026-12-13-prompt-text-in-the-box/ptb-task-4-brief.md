> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 4 section after the line of dashes.

# Prompt text in the box (steps 0 and 1) Implementation Plan

**Goal:** The build assembles every segmented prompt file from its source file and the box text files, gated by four checks, and the 25 segments that already have a fragment entry move their text into `context-engineering/composition` with every shipped surface byte-identical.

**Architecture:** One new std-only module, `src/markdown/prompt_assembly.rs`, shared by `build.rs` (by `#[path]`, like `prompt_markers.rs`) and the crate, replaces each `<!-- @box -->` segment body with its text file `docs/boxes/context-engineering/composition/files/<entry-key>/<segment>.md`. `build.rs` writes every assembled file into `OUT_DIR/prompts/`; the code reads only those. A migration script moves one segment at a time; an ignored dump test proves a step byte-neutral.

**Tech Stack:** Rust (build script, std only), Python 3 (box verbs, migration script, pytest), the `codescout box` CLI.

**Spec:** `docs/superpowers/specs/2026-12-13-prompt-text-in-the-box-design.md`

## Global Constraints

- `build.rs` stays std-only (no `[build-dependencies]`); the assembly uses the one marker parser, `src/markdown/prompt_markers.rs`.
- The 14 segmented files, in this order, are `PROMPT_SOURCES`: `src/prompts/source.md`, `src/prompts/workspace_onboarding_prompt.md`, and `src/prompts/guides/` `iron-laws-detail.md`, `librarian.md`, `librarian-runtime.md`, `progressive-disclosure.md`, `project-activation-bootstrap.md`, `project-activation-bootstrap-reminder.md`, `project-activation-bootstrap-subagent.md`, `scribe.md`, `scripting.md`, `symbol-navigation.md`, `tracker-conventions.md`, `workspace-state.md`.
- The box text folder is `docs/boxes/context-engineering/composition/files` (`BOX_TEXT_DIR`); a text file is any `*.md` in a folder directly under it.
- The marker is the line `<!-- @box -->` (`BOX_MARKER`), legal only as the whole body of a segment.
- A step is byte-neutral: every shipped surface after it equals the surface before it, byte for byte. A step that cannot be byte-neutral stops and asks the operator.
- No prompt text changes. Tool descriptions are out of scope (operator, S1).
- `iron-laws-detail.md`, `librarian-runtime.md` and `scripting.md` are assembled like the others but are not migrated.
- Every repository text is English. Commit each task by explicit path (`git commit -m ... -- <paths>`); the checkout is shared. Run `./scripts/gate.sh` before the plan is called done.
- Template and collection copies of `scripts/` stay byte-identical (`tests/test_context_composition_copies.py`).

## Review Focus

1. **CRLF.** A source file or text file with `\r\n` endings: the `@box` line matches trimmed, and the text is inserted byte for byte. Test in Task 1.
2. **The last segment of a `source.md` surface.** A `@box` segment just before `<!-- @end -->` must keep the slice's trailing LF, so `extract_surface` of the assembled file equals today's slice. Test in Task 1.
3. **A text file without a trailing newline** (the last segment of a guide that ends without one): copied and inserted with exactly its bytes. Test in Task 1 (assembly) and Task 7 (script).
4. **A leftover text file** after a supersede (two `*/<name>.md`): the build stops naming both paths. Test in Task 1.
5. **A fragment title that starts like another** (`iron-law:` and `iron-law-run-command:`): the migration script matches `<name>:` with the colon, exactly one entry. Test in Task 7.

---

### Task 4: A file that build.rs names is read by a program

**Files:**
- Modify: `src/librarian/code_refs.rs` (`include_named_paths` and the walk without an index, `read_by_a_program`)

**Interfaces:**
- Produces: `pub(crate) fn build_rs_paths(blob: &str, text: &str, root: &Path) -> Vec<String>` — for a source file named `build.rs`, every double-quoted string literal (outside `//` comments) whose content, resolved against the folder of `blob`, names an existing file or folder of the checkout; folders end with `/`. `include_named_paths` adds them to its set. `read_by_a_program` is true for a markdown path that equals a named file or lies under a named folder.

- [ ] **Step 1: Write the failing tests** beside `the_live_path_rule_reads_the_files_an_include_str_names`:
  - `a_folder_a_build_script_names_holds_files_read_by_a_program`: a temp checkout with `build.rs` holding `println!("cargo:rerun-if-changed=docs/x/files");` and `docs/x/files/k/a.md` → `read_by_a_program(root, "docs/x/files/k/a.md")` is `true`; `docs/x/other.md` is `false`.
  - `a_literal_in_a_comment_or_naming_nothing_counts_for_nothing`: `// "docs/x/files"` and `"docs/missing"` → `false`.

- [ ] **Step 2: Run them.** `scripts/with-slot.sh cargo test --lib librarian::code_refs` — Expected: FAIL.

- [ ] **Step 3: Implement** `build_rs_paths` and its use in both walks.

- [ ] **Step 4: Run them.** Same command. Expected: PASS, and the existing `code_refs` and `event_create_derived_tests` tests still PASS.

- [ ] **Step 5: Commit** `src/librarian/code_refs.rs` — `fix(librarian): a file under a path a build script names is read by a program`.

