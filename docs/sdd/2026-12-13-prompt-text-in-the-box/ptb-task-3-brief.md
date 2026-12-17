> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 3 section after the line of dashes.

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

### Task 3: The four gate checks and the package entry

**Files:**
- Create: `tests/prompt_text_in_the_box.rs`
- Modify: `tests/packaged_includes.rs`
- Modify: `Cargo.toml` (`exclude`)

**Interfaces:**
- Consumes: Task 1 (`codescout::markdown::prompt_assembly::{PROMPT_SOURCES, BOX_TEXT_DIR, box_segments, find_box_text}`, `codescout::markdown::prompt_markers::segments`/`seg_marker_name`).
- Produces, in `tests/prompt_text_in_the_box.rs`, pure functions over `&[(String, String)]` (path, text) so each check runs on synthetic input and on the checkout:
  - `fn box_text_left_in_source(texts: &[(String, String)], sources: &[(String, String)]) -> Vec<String>` — check 1. A line counts when, trimmed, it has 20 or more non-space characters, does not start with `#`, and is not an HTML comment line (starts with `<!--`, ends with `-->`). Each finding names the text file and line, and the source file and line.
  - `fn box_pairing(texts: &[(String, String)], sources: &[(String, String)]) -> Vec<String>` — check 2: every `@box` segment has exactly one text file named `<segment>.md`; every text file's stem is a `@box` segment of some source.
  - `fn duplicate_segment_names(sources: &[(String, String)]) -> Vec<String>` — check 3, over all sources together.

- [ ] **Step 1: Write the failing tests.**
  - `check_1_finds_a_box_line_still_in_the_source` (a text line `"Never pipe unbounded run_command output."` also in a source → one finding naming both places), `check_1_skips_headings_and_comment_lines` (`"## Path-relative annotation"` and `"<!-- serves: doc.update, doc.create -->"` in both → none), `check_1_skips_short_lines`.
  - `check_2_finds_a_box_without_text`, `check_2_finds_a_text_without_box`, `check_2_finds_two_texts_for_one_box`.
  - `check_3_finds_a_name_used_in_two_files`.
  - `the_checkout_passes_all_three_checks`: reads `PROMPT_SOURCES` and every text file under `BOX_TEXT_DIR` from `CARGO_MANIFEST_DIR`; asserts the three finding lists are empty; asserts the sources are 14 files and each holds at least one segment (the population is not empty).
  - In `tests/packaged_includes.rs`: `every_file_the_build_assembles_is_packaged`: every `PROMPT_SOURCES` path and every tracked file under `BOX_TEXT_DIR` (use `tracked`) is in `packaged_files("codescout")`.

- [ ] **Step 2: Run them.** Run: `scripts/with-slot.sh cargo test --test prompt_text_in_the_box --test packaged_includes` — Expected: the synthetic tests FAIL (functions missing → compile error until Step 3); after Step 3 the packaged test passes with zero text files.

- [ ] **Step 3: Implement** the three functions, and add `"!docs/boxes/context-engineering/composition/files/"` to `Cargo.toml` `exclude`.

- [ ] **Step 4: Prove the exclude entry ships a text file.** Create `docs/boxes/context-engineering/composition/files/zz-probe/probe.md`; run `cargo package --list --allow-dirty -p codescout | grep composition/files`. Expected: `docs/boxes/context-engineering/composition/files/zz-probe/probe.md`. Delete the probe folder. If the pattern does not ship it, try `…/files/**` and record which form works in the commit message.

- [ ] **Step 5: Run the tests.** Step 2 command. Expected: PASS.

- [ ] **Step 6: Commit** `tests/prompt_text_in_the_box.rs tests/packaged_includes.rs Cargo.toml` — `test(prompts): the gate checks that box text left the source, pairs each @box with one text, keeps segment names unique and ships the texts`.

