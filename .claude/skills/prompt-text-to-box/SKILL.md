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
   `iron-laws-detail.md`, `librarian-runtime.md` and `scripting.md` have none. Do not file or move
   them until the proposal `knowledge/adr/2026-12-14-a-composition-fragment-of-a-reference-document-takes-no-part`
   is decided.
2. A peer may own some fragments (`context-miner.md`, `write-answers.md`). Leave those segments.
3. `codescout box context-engineering/composition list` shows what exists. A segment that already has a
   text file is done.

## Steps

1. **Worktree.** `git worktree add .worktrees/step-<file> -b step-<file> experiments`. Work there. Note
   `git rev-parse HEAD` as `<base>`.
2. **Dump before.** `PROMPT_SURFACE_DUMP=<dir>/before scripts/with-slot.sh cargo test --lib
   prompts::surface_dump::dump_every_shipped_surface -- --ignored`. It writes every shipped surface, one
   file each. The step tool is temporary; see the header of `src/prompts/surface_dump.rs`.
3. **Table.** Write `TABLE.json` outside the repository (format: the header of `add_entries.py`).
   - One `feature` per distinct thing a model can do or know because of the text. Title "the prompt …",
     body "The prompt says …". Never join two claims in one feature.
   - One `fragment` per segment: `name`, a `summary` of a few words, `holds` (one sentence), and the
     index of the feature it provides. Several fragments may share a feature. A segment that states
     several claims gives a list of indexes, `"feature": [2, 3]`, one feature per claim. A segment that gives no feature
     alone (a heading, an intro) takes the feature of the section it opens or sits in: the nearest
     heading above it. With no heading above it, give it a feature of its own.
   - A feature body must cover every claim of every fragment that points to it. If a fragment holds a
     claim that no feature states, add a feature.
   - Copy conditions, scopes and hedges exactly: "at `project` scope", "under `CODESCOUT_GUARDS=strict`",
     "usually", "when it is pure". A `holds` that drops one makes a claim the text does not make.
   - Re-read each `holds` against its segment before you file: every number, tool name, field name and
     condition must be in the text.
4. **File the entries.** `python3 .claude/skills/prompt-text-to-box/add_entries.py TABLE.json features`,
   then `… fragments`. `--dry-run` prints the calls; the `fragments` dry run works only after the
   features are filed, because a fragment needs its feature key. The script notes a segment of the source
   that the table does not name, and refuses a fragment for a segment the source lacks. A `commit:
   new-entries` box commits each add. A repeated run is safe: a live feature with the title, and a live
   fragment titled `<name>: …`, are skipped.
5. **Move the text.** `python3 scripts/prompt-text-to-box.py --dry-run SEGMENT…`, then without
   `--dry-run`. While it runs it prints, per segment, `attached: … (committed)` and a `git add … && git
   commit …` pair. Ignore both: nothing is committed yet, and the closing summary covers the files. At
   the end it prints `next, as two calls:` (a `git add` and a `git commit`) and one `reaffirm` line per
   fragment. Run, one command per call: the `git add`, the `git commit`, then each `reaffirm`. The commit
   message must end with the attribution line of the repository. Each `reaffirm` edits its entry file and
   prints its own `git add … && git commit …` line: run it, or commit the entry files together (list
   them; never `git add` a directory). The worktree must be clean afterwards.
6. **Dump after.** The step 2 command with `<dir>/after`, then `diff -r <dir>/before <dir>/after`. The
   diff must be empty. If it is not, stop: the step changed what a model reads.
7. **Prove nothing is lost.** `python3 .claude/skills/prompt-text-to-box/verify_migration.py <base> HEAD`.
   `<base>` is the commit before the first step of the files you verify (the step 1 commit, for one
   file). For a series, use the commit before the first step of the series. Required: exit 0, which
   means `lost 0`, `new 0` and no `text_file_wrong`. Every `changed` segment needs a commit that
   explains it (`git log -S'<text>'`): a change does not fail the run. A file that was added after
   `<base>` is compared with itself at the commit that added it.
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
- A tool-description change is not this project's work: tool descriptions stay in source.
- A segment you edit later: edit its text file, then `reaffirm` its fragment. Never edit the `@box` line.
- A table written by a small model needs the check of step 3: it kept the shape right and dropped
  conditions, and it let one coarse feature cover fragments whose claims it did not state.
- The loss check proves that text is unchanged, not that a fragment describes it well. A human or a second
  model reads the `holds` lines against the text.

## Done

The dump diff is empty, `verify_migration.py` exits 0, the suites above are green, and the branch is
merged into `experiments` and not pushed.
