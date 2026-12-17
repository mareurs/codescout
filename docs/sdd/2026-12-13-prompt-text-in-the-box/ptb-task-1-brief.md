> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 1 section after the line of dashes.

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

### Task 1: The shared assembly module

**Files:**
- Create: `src/markdown/prompt_assembly.rs`
- Modify: `src/markdown/mod.rs` (add `pub mod prompt_assembly;`)
- Modify: `src/markdown/prompt_markers.rs` (add `seg_marker_name`)

**Interfaces:**
- Produces, in `prompt_markers.rs`: `pub fn seg_marker_name(line: &str) -> Option<&str>` — the `NAME` of a `<!-- @seg NAME -->` line, trimmed, else `None` (built on `classify`).
- Produces, in `prompt_assembly.rs` (std only; reaches the parser as `super::prompt_markers`, which resolves both in the crate and in `build.rs`, where both files are root modules):
  - `pub const BOX_MARKER: &str = "<!-- @box -->";`
  - `pub const BOX_TEXT_DIR: &str = "docs/boxes/context-engineering/composition/files";`
  - `pub const PROMPT_SOURCES: &[&str]` — the 14 paths of Global Constraints, relative to the manifest folder.
  - `pub enum AssemblyError { BoxNotAlone { line: usize }, NoText { segment: String }, ManyTexts { segment: String, found: Vec<PathBuf> }, Read { path: PathBuf, error: String } }` with `Display` naming the line, the segment and the paths, and `std::error::Error`.
  - `pub fn is_box_line(line: &str) -> bool` — the trimmed line equals `BOX_MARKER`.
  - `pub fn find_box_text(files_dir: &Path, segment: &str) -> Result<PathBuf, AssemblyError>` — exactly one `files_dir/*/<segment>.md`; a missing `files_dir` is zero matches.
  - `pub fn assemble(text: &str, files_dir: &Path) -> Result<String, AssemblyError>` — `text` with each `@box` line replaced by the bytes of its text file; every marker line kept. A `@box` line is legal only when the line before it is a `@seg` marker and the line after it is a marker line or the end of the text; otherwise `BoxNotAlone { line }` (1-based).
  - `pub fn box_segments(text: &str) -> Vec<(String, usize)>` — `(segment name, marker line)` of each `@box` segment, for the checks.

- [ ] **Step 1: Write the failing tests** in `prompt_assembly.rs` `#[cfg(test)] mod tests`, each with a `tempfile::TempDir` as `files_dir`:
  - `a_text_without_box_lines_is_returned_unchanged`: `assemble("<!-- @seg a -->\nA\n", dir)` == `"<!-- @seg a -->\nA\n"`.
  - `a_box_segment_takes_its_text_file`: `files/k1/a.md` holds `"A1\n\nA2\n"`; `assemble("<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->\nB\n")` == `"<!-- @seg a -->\nA1\n\nA2\n<!-- @seg b -->\nB\n"`.
  - `a_crlf_box_line_is_a_box_line`: the same with `"\r\n"` endings in the source; the text file's bytes are inserted unchanged.
  - `a_text_without_a_trailing_newline_is_inserted_as_it_is`: `files/k/z.md` = `"last"`; `assemble("<!-- @seg z -->\n<!-- @box -->\n")` == `"<!-- @seg z -->\nlast"`.
  - `a_box_segment_before_end_keeps_the_surface_slice`: source `"<!-- @surface s -->\n<!-- @seg a -->\n<!-- @box -->\n<!-- @end -->\n"`, text `"A\n"`; `extract_surface(&assembled, "s")` == `Some("<!-- @seg a -->\nA\n")`.
  - `a_box_line_with_other_body_text_is_refused`: `"<!-- @seg a -->\n<!-- @box -->\nmore\n"` → `Err(BoxNotAlone { line: 2 })`; and `"prose\n<!-- @box -->\n"` → `BoxNotAlone { line: 2 }`.
  - `a_missing_text_is_refused_naming_the_segment`: no file → `Err(NoText { segment: "a" })`.
  - `two_texts_for_one_segment_are_refused_naming_both`: `files/k1/a.md` and `files/k2/a.md` → `Err(ManyTexts { segment: "a", found })` with both paths in `found`.
  - `box_segments_lists_only_box_segments`: `[("a", 1)]` for `"<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->\nB\n"`.
  - In `prompt_markers.rs` tests: `seg_marker_name_reads_the_name` (`Some("a-b")` for `"  <!-- @seg a-b -->\r\n"`, `None` for `"<!-- @end -->"` and for prose).

- [ ] **Step 2: Run them to see them fail.** Run: `scripts/with-slot.sh cargo test --lib markdown::prompt_assembly markdown::prompt_markers::tests::seg_marker_name` — Expected: compile errors (the module and functions do not exist).

- [ ] **Step 3: Implement** the interfaces above. The module doc says it is std-only and `#[path]`-included by `build.rs`, like `prompt_markers.rs`.

- [ ] **Step 4: Run them to see them pass.** Same command. Expected: all PASS; `cargo clippy --all-targets -- -D warnings` clean.

- [ ] **Step 5: Commit** `src/markdown/prompt_assembly.rs src/markdown/mod.rs src/markdown/prompt_markers.rs` — `feat(prompts): one std-only assembly of @box segments from the box text files`.

