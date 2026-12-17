> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 6 section after the line of dashes.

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

