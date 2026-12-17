> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 2 section after the line of dashes.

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

