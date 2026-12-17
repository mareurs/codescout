# Prompt text in the box (steps 0 and 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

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

### Task 2: The build assembles every segmented file; the code reads only the assembled files

**Files:**
- Modify: `build.rs` (`emit_prompt_surfaces`)
- Modify: `src/prompts/mod.rs` (macro `assembled!`; `SUBAGENT_OPENING_BODY`, `REMINDER_OPENING_BODY`, `topic_body`, `load_prompt`, the tests at the `stripped!(include_str!(…guides…))` sites; delete `stripped!` and its test `stripped!(concat!(…))`)
- Modify: `src/prompts/source.rs` (the two `the_build_script_writes_*` tests)
- Modify: `src/server.rs` (`static_doc_sources`, and its test `static_doc_sources_hold_no_seg_marker`)
- Create: `src/prompts/surface_dump.rs` (`#[cfg(test)]`, declared in `mod.rs`)

**Interfaces:**
- Consumes: Task 1 (`assemble`, `PROMPT_SOURCES`, `BOX_TEXT_DIR`, `BOX_MARKER`).
- Produces: `OUT_DIR/prompts/<path under src/prompts/>` for each of `PROMPT_SOURCES` except `source.md`, assembled and stripped of `@seg` lines; `OUT_DIR/server_instructions.md` and `OUT_DIR/onboarding_prompt.md` as today, sliced from the assembled `source.md`.
- Produces: `macro_rules! assembled { ($path:literal) => { include_str!(concat!(env!("OUT_DIR"), "/prompts/", $path)) } }` in `mod.rs`, `pub(crate) use assembled;`. Callers write `assembled!("guides/librarian.md")`.

- [ ] **Step 1: Record the surfaces before the change.** Write `src/prompts/surface_dump.rs` with one `#[test] #[ignore]` `dump_every_shipped_surface`: when `PROMPT_SURFACE_DUMP` names a folder, it writes one file per surface there: `server_instructions.md` (`SERVER_INSTRUCTIONS`), `onboarding_prompt.md` (`load_prompt("onboarding_prompt.md")`), `workspace_onboarding_prompt.md` (`load_prompt("workspace_onboarding_prompt.md")`), `subagent_opening.md`, `reminder_opening.md`, one `guide-<topic>.md` per topic of `topic_body` (`librarian`, `tracker-conventions`, `progressive-disclosure`, `workspace-state`, `symbol-navigation`, `project-activation-bootstrap`, `scribe`), and the three internal guides as read today. Commit nothing yet. Run on the unchanged code: `PROMPT_SURFACE_DUMP=<scratch>/before scripts/with-slot.sh cargo test --lib surface_dump -- --ignored`. Expected: 15 files in `<scratch>/before`.

- [ ] **Step 2: Write the failing tests.**
  - In `src/server.rs` tests, rename and widen `static_doc_sources_hold_no_seg_marker` to `static_doc_sources_hold_no_prompt_marker`: no `content` holds a `@seg` marker line or a `<!-- @box -->` line.
  - In `src/prompts/source.rs`, the two tests compare `strip_segment_markers(extract_surface(&assemble(SOURCE, &manifest.join(BOX_TEXT_DIR))?, NAME)?)` with `SERVER_INSTRUCTIONS` / `RAW_ONBOARDING_PROMPT` (`manifest` = `env!("CARGO_MANIFEST_DIR")`). These pass before and after; they pin that `build.rs` assembles before it slices.
  - In `surface_dump.rs`: `every_assembled_guide_equals_its_source_assembled_at_test_time` — for each `PROMPT_SOURCES` path but `source.md`, the `OUT_DIR/prompts/…` text (read with `std::fs::read_to_string(concat!(env!("OUT_DIR"), "/prompts/") + path)`) equals `strip_segment_markers(assemble(file text, files_dir))`. Expected now: FAIL (no `OUT_DIR/prompts/`).

- [ ] **Step 3: Run them.** Run: `scripts/with-slot.sh cargo test --lib surface_dump server::tests::static_doc_sources prompts::source` — Expected: the assembled-guide test FAILS, the others PASS.

- [ ] **Step 4: Implement.**
  - `build.rs`: add `#[allow(dead_code)] #[path = "src/markdown/prompt_assembly.rs"] mod prompt_assembly;`. In `emit_prompt_surfaces`, assemble `source.md` before `extract_surface`; then for every other `PROMPT_SOURCES` path, assemble, strip `@seg` lines, and write `OUT_DIR/prompts/<path without "src/prompts/">` (create `OUT_DIR/prompts/guides/`). An `AssemblyError` panics with its `Display` and the file path. The `rerun-if-changed` lines are literal strings: `src/prompts/source.md`, `src/prompts/workspace_onboarding_prompt.md`, `src/prompts/guides`, `src/markdown/prompt_markers.rs`, `src/markdown/prompt_assembly.rs`, `build.rs`, and `docs/boxes/context-engineering/composition/files` when that folder exists, else its parent `docs/boxes/context-engineering/composition` (a missing rerun path would rerun the build script on every build). Write the folder path once as a literal; take the parent with `Path::parent`.
  - `mod.rs`: `assembled!` replaces every `stripped!(include_str!("guides/…"))`, `stripped!(include_str!("workspace_onboarding_prompt.md"))` and `strip_segment_markers(include_str!("guides/…"))` site, in code and in tests. The `segmented()` test helper and `segmented_covers_the_whole_scope` keep reading the raw files. Delete `stripped!` and the test that exercises it.
  - `server.rs`: `content: crate::prompts::assembled!("guides/librarian.md")`.
  - `surface_dump.rs`: its reads switch to the new API (`assembled!` for the three internal guides) in the same change, so the "after" dump reads what the code ships.

- [ ] **Step 5: Run the tests and the dump.** Run the Step 3 command: all PASS. Run `PROMPT_SURFACE_DUMP=<scratch>/after scripts/with-slot.sh cargo test --lib surface_dump -- --ignored`, then `diff -r <scratch>/before <scratch>/after`. Expected: no output (byte-neutral). Run `scripts/with-slot.sh cargo test --lib prompts` — Expected: PASS.

- [ ] **Step 6: Commit** `build.rs src/prompts/mod.rs src/prompts/source.rs src/prompts/surface_dump.rs src/server.rs` — `refactor(prompts): build.rs assembles every segmented prompt file into OUT_DIR, and the code reads only the assembled files (byte-neutral)`.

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

### Task 5: The scanners read the text files

**Files:**
- Modify: `tests/doc_tool_refs.rs` (`present_tense_surfaces`)
- Modify: `src/librarian/tools/audit_doc_refs/mod.rs` (`DEFAULT_AUDIT_EXCLUDES` and `prompt_payload_excludes_survive_a_glob_widening_but_spare_the_readme`)

- [ ] **Step 1: Write the failing test.** In `prompt_payload_excludes_survive_a_glob_widening_but_spare_the_readme`, add a payload `docs/boxes/context-engineering/composition/files/k/a.md` to the temp tree and widen the include set with `docs/**/*.md`; assert it is dropped.

- [ ] **Step 2: Run it.** `scripts/with-slot.sh cargo test --lib audit_doc_refs::tests::prompt_payload_excludes` — Expected: FAIL.

- [ ] **Step 3: Implement.** Add `"docs/boxes/context-engineering/composition/files/**"` to `DEFAULT_AUDIT_EXCLUDES`, with one line in the doc comment above it (the text files are prompt payloads too). In `present_tense_surfaces`, do not add the box text folder yet: its `quickref-activate-home` text fails the parameter scan on `workspace(activate, foreign)`, and a byte-neutral step cannot reword it (the residual `2026-12-13-doc-tool-refs-does-not-scan-the-prompt-text-files-in-the-box` holds the follow-up).

- [ ] **Step 4: Run.** The Step 2 command and `scripts/with-slot.sh cargo test --test doc_tool_refs` — Expected: PASS.

- [ ] **Step 5: Commit** `tests/doc_tool_refs.rs src/librarian/tools/audit_doc_refs/mod.rs` — `fix(prompts): the dead-call scan reads the box text files and the doc-ref audit leaves them out like the other prompt payloads`.

### Task 6: The box verbs and readmes know the text files

**Files (template, then the same bytes in the collection copy):**
- Modify: `.codescout/box/templates/context-composition/scripts/compose.py` (`body_of`, `text_length`, the docstring)
- Modify: `.codescout/box/templates/context-composition/scripts/check.py` (`main`, the docstring)
- Modify: `.codescout/box/templates/context-composition/scripts/tests/test_compose.py`, `test_check.py`
- Modify: `.codescout/box/templates/context-composition/readme.md`, `docs/boxes/context-engineering/composition/readme.md`
- Copy: every changed file under `scripts/` to `docs/boxes/context-engineering/composition/scripts/`

**Interfaces:**
- Consumes: `pg.split_anchor`, `pg.drifted(box)`, `Graph.edges(key, "out", {"part_of"})`.
- Produces: `compose` prints a text file's bytes for a fragment whose anchor has no `#` fragment and whose path matches `*/files/<key>/<name>.md` (the text file); `text_length` counts it. `check` prints `<key>: drifted; re-read it and the surfaces it is part of: <surface key>, …` for each live fragment in `pg.drifted(box)`, and no longer prints `provides no feature`.

- [ ] **Step 1: Write the failing tests.**
  - `test_compose.py`: `test_a_text_file_anchor_prints_the_text` — a fragment anchored at `docs/boxes/context-engineering/composition/files/k/a.md` (fake file holding `"A text\n"`) prints the block `== k — docs/boxes/…/files/k/a.md` followed by `A text`.
  - `test_check.py`: `test_a_fragment_without_provides_is_no_finding`; `test_a_drifted_fragment_names_its_surfaces` (fake `decisions` answer marks `k` drifted; `k` is `part_of` `s1` and `s2` → one line naming both).

- [ ] **Step 2: Run them.** `python3 -m pytest .codescout/box/templates/context-composition/scripts/tests --import-mode=importlib -q` — Expected: the three FAIL.

- [ ] **Step 3: Implement**, update both docstrings, and add to both readmes, in the collection's own words: a migrated fragment's text is its file `files/<entry-key>/<segment>.md` and the fragment anchors that file; to change the text, edit that file; a superseded fragment's text file moves to the new entry's folder (`git mv`) in the same commit; a dropped fragment's segment leaves its source file, with its text file; a fragment may have no `**Provides:**`. Copy the changed `scripts/` files to the collection.

- [ ] **Step 4: Run.** `python3 -m pytest .codescout/box/templates/context-composition/scripts/tests docs/boxes/context-engineering/composition/scripts/tests tests/test_context_composition_copies.py --import-mode=importlib -q` and `codescout box context-engineering/composition check`. Expected: PASS; `no findings.`

- [ ] **Step 5: Commit** the template folder, the collection `readme.md` and `scripts/` — `feat(box): context-composition: compose reads a fragment's text file, check names a drifted fragment's surfaces and needs no Provides`.

### Task 7: The migration script and the prompt README

**Files:**
- Create: `scripts/prompt-text-to-box.py`
- Create: `tests/test_prompt_text_to_box.py`
- Modify: `src/prompts/README.md`

**Interfaces:**
- Produces: `scripts/prompt-text-to-box.py <segment>...` — for each name: finds the one `PROMPT_SOURCES` file holding `<!-- @seg <name> -->` (the list is read from `src/markdown/prompt_assembly.rs`, not copied); takes the segment body exactly as the parser cuts it (from the line after the marker to the line before the next `@seg`/`@surface`/`@end` marker line, or the end of the file); finds the one live `fragment` of `context-engineering/composition` whose title starts with `<name>:`; writes the body's bytes to a temp `<name>.md`; runs `codescout box context-engineering/composition edit <key> --attach <tmp>`; replaces the body in the source file with `<!-- @box -->` and the source's line ending. It refuses, writing nothing, when a name has zero or two sources, zero or two fragments, or is already `@box`. It ends by printing the paths it changed and the next two commands: the commit by path, then `codescout box context-engineering/composition reaffirm <key> --anchor docs/boxes/context-engineering/composition/files/<key>/<name>.md`.

- [ ] **Step 1: Write the failing tests** (a temp checkout with a fake `codescout` on `PATH` that records its argv and copies the attached file):
  - `test_a_segment_moves_and_its_body_becomes_the_box_line`: after the run the source holds `<!-- @seg a -->\n<!-- @box -->\n<!-- @seg b -->`, and the attached file's bytes equal the old body.
  - `test_a_last_segment_without_newline_keeps_its_bytes`.
  - `test_the_title_prefix_needs_the_colon`: fragments titled `iron-law: …` and `iron-law-run-command: …`; moving `iron-law` picks the first only.
  - `test_a_name_that_is_already_box_is_refused_and_nothing_is_written`.

- [ ] **Step 2: Run them.** `python3 -m pytest tests/test_prompt_text_to_box.py -q` — Expected: FAIL.

- [ ] **Step 3: Implement** the script; add to `src/prompts/README.md` one section, `## Where prompt text lives`: a segment whose body is `<!-- @box -->` has its text in `docs/boxes/context-engineering/composition/files/*/<segment>.md`; edit that file; `build.rs` assembles it; the gate checks of Task 3; `scripts/prompt-text-to-box.py` moves a segment.

- [ ] **Step 4: Run.** Step 2 command. Expected: PASS.

- [ ] **Step 5: Commit** `scripts/prompt-text-to-box.py tests/test_prompt_text_to_box.py src/prompts/README.md` — `feat(prompts): a script moves a segment's text into its fragment, and the README says where prompt text lives`.

### Task 8: Step 1 — the 25 existing fragments move

**Files:**
- Modify: `src/prompts/source.md`, `src/prompts/guides/project-activation-bootstrap.md`, `…-reminder.md`, `…-subagent.md`
- Create: 25 text files under `docs/boxes/context-engineering/composition/files/`
- Modify: the 25 fragment entries (anchors), the `context-engineering/context-map` entries and the documents whose anchors these four files change

- [ ] **Step 1: Dump the surfaces before.** `PROMPT_SURFACE_DUMP=<scratch>/s1-before scripts/with-slot.sh cargo test --lib surface_dump -- --ignored`.

- [ ] **Step 2: Move the 25 segments.** List them: `git grep -h -o -E 'src/prompts/[a-z_/.-]+\.md#@[a-z0-9-]+' -- docs/boxes/context-engineering/composition | sed 's/.*#@//' | sort -u` (expect 25 names). Run `scripts/prompt-text-to-box.py <the 25 names>`. Commit the four source files and the 25 `files/<key>/` folders by path with the message `refactor(prompts): the 25 segments that have a fragment take their text from the box (byte-neutral)`.

- [ ] **Step 3: Prove byte-neutral.** Dump to `<scratch>/s1-after`; `diff -r <scratch>/s1-before <scratch>/s1-after`. Expected: no output. Any difference: revert the step's commit and stop (Global Constraints).

- [ ] **Step 4: Move the anchors.** For each fragment, run the `reaffirm … --anchor docs/boxes/context-engineering/composition/files/<key>/<name>.md` line the script printed; commit the 25 entries by path.

- [ ] **Step 5: Re-hash what the four files changed.** `codescout box check` (all boxes) lists the `context-map` surface entries whose whole-file anchors changed: re-read each, then `reaffirm`. For documents: `git grep -l -E 'src/prompts/(source|guides/project-activation-bootstrap[a-z-]*)\.md' -- docs/superpowers` and `codescout anchors <doc>` on each; a `changed` or `gone` anchor on a moved segment is re-pointed with `--drop` plus `--anchor <its text file>` (never a bare `--anchor` list: it replaces every anchor). Commit by path.

- [ ] **Step 6: Run the checks.** `scripts/with-slot.sh cargo test --test prompt_text_in_the_box --test packaged_includes`; `codescout box context-engineering/composition check`; `codescout box context-engineering/composition compose tracking verify` (prints the text files' text). Expected: PASS, `no findings.`, exit 0.

- [ ] **Step 7: Gate.** `./scripts/gate.sh` in a clean worktree of this branch (the shared checkout may hold peers' work). Expected: green.
