> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 8 section after the line of dashes.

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
