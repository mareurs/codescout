---
name: prompt-text-to-box
description: "Use when the text of the segments of a prompt file under src/prompts/ must move into the context-engineering/composition box: a prompt file still holds its text, a guide has a delivery surface and a segment is not yet a fragment with a text file, or you must prove that such a move lost no text."
---

# prompt-text-to-box

One prompt file at a time, the text of its segments moves out of the source into
`docs/boxes/context-engineering/composition/files/<entry-key>/<segment>.md`. The source keeps the line
`<!-- @seg NAME -->` and a body of the one line `<!-- @box -->`. `build.rs` puts the text back, so a
model reads the same bytes as before. Design: `docs/superpowers/specs/2026-12-13-prompt-text-in-the-box-design.md`.

Never push. One file per step, in its own worktree, merged into `experiments` by fast-forward.

## Before you start

1. The file must have a delivery surface: a `context-map` entry "a model reads …" that names it.
   `iron-laws-detail.md`, `librarian-runtime.md` and `scripting.md` have none. They wait for the proposal
   `knowledge/adr/2026-12-14-a-composition-fragment-of-a-reference-document-takes-no-part`.
2. A peer may own some fragments (`context-miner.md`, `write-answers.md`). Leave those segments.
3. `codescout box context-engineering/composition list` shows what exists. A segment that already has a
   text file is done.

## Steps

1. **Worktree.** `git worktree add .worktrees/step-<file> -b step-<file> experiments`. Work there.
2. **Dump before.** `PROMPT_SURFACE_DUMP=<dir>/before scripts/with-slot.sh cargo test --lib
   prompts::surface_dump::dump_every_shipped_surface -- --ignored`. It writes every shipped surface, one
   file each. The step tool is temporary; see the header of `src/prompts/surface_dump.rs`.
3. **Table.** Write `TABLE.json` (format in the header of `add_entries.py`), outside the repository:
   - one `feature` per thing a model can do or know because of the text (title "the prompt …");
   - one `fragment` per segment: `name`, a `summary` of a few words, `holds` (one sentence), and the
     index of the feature it provides. A segment that gives no feature alone (a heading) still takes the
     feature of its section.
4. **File the entries.** `python3 .claude/skills/prompt-text-to-box/add_entries.py TABLE.json features`,
   then `… fragments`. Use `--dry-run` first. A `commit: new-entries` box commits each add. A repeated run
   is safe: a title already filed counts as done.
5. **Move the text.** `python3 scripts/prompt-text-to-box.py --dry-run SEGMENT…`, then without
   `--dry-run`. It prints a commit line and one `reaffirm` line per fragment: run them, one command per
   call. `git add` and `git commit` are two calls; never `git add` a directory.
6. **Dump after.** The same command with `<dir>/after`, then `diff -r <dir>/before <dir>/after`. The diff
   must be empty. If it is not, stop: the step changed what a model reads.
7. **Prove nothing is lost.** `python3 .claude/skills/prompt-text-to-box/verify_migration.py <base> HEAD`
   with `<base>` the commit before the first step of the project. Required: `lost 0`, `new 0`, no
   `text_file_wrong`. Every `changed` segment needs a commit that explains it (`git log -S'<text>'`).
8. **Run the suites that read prompt files**, all of them; one that "looks unrelated" is the one that
   fails at the gate. With `scripts/with-slot.sh cargo test --lib`: `prompts::`, `tools::guide`, `server::`,
   `markdown::`, `tools::doc`, `tools::onboarding`. Integration: `doc_tool_refs`, `packaged_includes`,
   `prompt_text_in_the_box`. Python: `python3 ./scripts/python-tests.py --lane light` (the probe
   `scripts/probe_guide_section_use.py` reads guides through `read_guide`). Then `codescout box
   context-engineering/composition check`: a `drifted` finding means a fragment's anchor changed.
9. **Merge.** In ONE call: `git merge experiments` in the worktree, then `git -C <main> merge --ff-only
   step-<file>`. `experiments` moves all day, so two calls fail. Delete the worktree and the branch.
10. **Gate.** After a series of steps, run `./scripts/gate.sh` in a clean worktree, in the background.

## Traps

- A reader of the raw prompt file sees only markers for a moved segment. Read the assembled text:
  `assembled!` in Rust, `read_guide` in Python.
- Compute a feature's entry key from the box, not by slugging the title: keys are dated and cut at about
  64 characters. `add_entries.py` does this.
- A tool-description change is not this project's work: tool descriptions stay in source.
- A segment you edit later: edit its text file, then `reaffirm` its fragment. Never edit the `@box` line.

## Done

The dump diff is empty, `verify_migration.py` shows `lost 0`, the suites above are green, and the
branch is merged into `experiments` and not pushed.
