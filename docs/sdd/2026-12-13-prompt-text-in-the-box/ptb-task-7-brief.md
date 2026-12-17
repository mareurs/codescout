> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 7 section after the line of dashes.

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

