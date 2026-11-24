# A box holds its memories and the files of its entries

Date: 2026-11-24. Status: proposed, waits for the operator's approval.
Sources: the horizon entry `2026-11-24-a-box-carries-helper-scripts-that-are-not-verbs-a-readme` and the friction `2026-11-24-a-collection-readme-needs-a-property-for-raw-files-of-any`.
Rests on: the proposed ADR `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a` (memory is an entry of a box).

## Intent

An agent should find knowledge close to the work it does. Today a box holds only Markdown entries.
The knowledge around a box lives elsewhere:

- Memories are topics in `.codescout/memories/`, which belong to no box.
- Helper scripts that are not verbs live in a scratchpad or in `scripts/` (for example `scripts/repoint_files.py`), and a session loses the scratchpad ones. The claude-plugins bug migration of 2026-11-24 wrote three such scripts, and the next migration must write them again.
- Raw files (PDF, HTML, scans, exports) cannot be in a box at all: `place()` (`src/librarian/lifecycle/layout.rs:113`) refuses every file whose name does not end in `.md`, so `codescout box <key> check` reports `<path>: is not a markdown file`.

This design gives a box two things: memory entries, and a folder of files for each entry.

## Goals, non-goals, anti-goals

Goals:
- A box can hold memory entries. An agent that opens `codescout box <key>` sees their titles.
- A memory links to other memories with `[[key]]`, in its own box or in another box.
- Any entry can own files of any type: scripts, PDFs, exports. They sit in the box folder, beside the entry.
- Raw files are not committed by default. One flag commits a file.
- `check` finds a file folder with no entry, and a link in a body to a file that is missing.
- `promote` and `end` keep the files with their entry.

Non-goals:
- A second memory store. The topic store and its move into boxes stay as the ADR describes.
- A list of the memories of other boxes in the open view. The operator chose links only (2026-11-24): a box that cites a memory from another box does not show it in its own open view.
- A check of links across boxes. `check` reads one folder today; the horizon entry `box-to-box-edges-are-relation-lines-in-the-readme` owns that gap.
- An index file of scripts. The entry that owns a script is its index card.
- New rules for verbs. A file in a box folder is never a verb, and the verb rules (test, door) do not apply to it.

Anti-goals:
- A file that the agent did not mark as tracked is never committed, and never staged by a commit line that codescout prints.
- No new core verb, and no second way to attach a file.
- No secret reaches git by default.

## Approaches

The operator chose A on 2026-11-24.

- **A. One model: the files of an entry. Chosen.** Any entry can own the folder `files/<entry-key>/` in its box folder. Scripts and raw files both attach to an entry. A reusable helper attaches to a `memory` entry that says what it does and how to run it. A one-off migration script attaches to the entry of that migration. It costs one thing: an agent finds a helper only through the title of the entry that owns it.
- **B. Two models.** Helpers in `.codescout/box/scripts/<key>/helpers/`, listed by their first docstring line in the open view; raw files as in A. Lost: two surfaces for the files of a box, and the helpers sit apart from the entries that explain them (Iron Law 1).
- **C. Raw files only, and lighter verbs for helpers.** Lost: it weakens the test rule and the door rule, which are exactly what a helper cannot keep. The check that the horizon entry asked for shows this: `measure` and `repoint` write only through the door, but the helpers that exist (`scripts/repoint_files.py`, the claude-plugins migration scripts) rewrite plain files.

## Design

### Memory entries

- `memory` is an entry kind. A box takes it when its readme lists `memory` in `entry_kinds`, as `laws` lists `law` and `gotcha`.
- A memory lives as the `laws` entries live: a status of class `deferred` with `revisit_by` keeps a confirmed memory out of the hot view, `entry_cap` limits its size, and `memory` in `anchored_kinds` delivers its title when a tool reads or edits an anchored file.
- A memory has one home box. Other boxes and other memories cite it with `[[key]]`. Keys are repo-wide, so a link resolves from any box.
- The open view of a box lists its live memories by title, after the hot view. A long list is cut with a line that names the call for the rest.
- Which kinds the list shows: the readme key `memory_kinds`, `[memory]` when absent. The `laws` box sets `memory_kinds: [law, gotcha]`, so its `in-force` laws and gotchas are listed by title as well (the operator, 2026-11-24). The key costs one readme key; it is worth it because the `laws` entries are the ADR's repo memories and no kind of theirs needs to change.

### The files of an entry

- The folder of an entry is `<box folder>/files/<entry-key>/`. The folder itself is the list of its files: the entry has no frontmatter field for them.
- The body of an entry may link a file by its relative path, for example `files/<entry-key>/migrate.py`.
- `codescout box <key> add --attach <file>` and `codescout box <key> edit <entry> --attach <file>` copy the file into the folder and say in one line where it went and whether it is tracked. `--attach` may repeat.
- A file is local (ignored by git) unless the call adds `--track`. There is no readme key that turns the default around (builder's call, 2026-11-24: one default for every box, so no file is ever committed without its own flag).
- `files/.gitignore` is the one list of tracked files (see Calls of the builder). Every `--attach` sets the line of its file to match its flag, so a local attach of a name that was tracked before removes the old `!` line.
- To remove a file, delete it. `check` reports a `!` line whose file is gone, and names the line to delete.
- `show <entry>` lists the files of the entry with their size and `tracked` or `local`. The hot view does not list them.
- Run a script with `codescout py <path>`, as any other script of the repository.

### What the commands do with the folder

- The loader (`place()` and the tree walk) skips `files/` in a collection folder: no file below it is an entry, and no file below it is refused.
- The `files/` subtrees are outside the key space (`.codescout/key-space.toml`, by whole subtree, as for `.codescout/box/templates`). A tracked `notes.md` or `readme.md` below `files/` then takes no repo-wide key and blocks no box key (builder's call, 2026-11-24; `scan::list_paths` and `key_of` would otherwise key every tracked `.md` there).
- `check` reports a folder `files/<name>/` whose `<name>` is no entry of the box, and a link in the body of a live entry to a file below `files/` that does not exist. Links in entries of a terminal status are not checked, so a promoted or closed entry keeps its old links without a finding. A local file that is missing is reported as `not on this machine`, not as an error, because a local file exists on one machine only.
- `end` moves the stream folder, so `files/` moves with it. Nothing to add.
- `promote` moves `files/<old-key>/` to `files/<new-key>/` in the target box, rewrites `files/<old-key>/` to `files/<new-key>/` in the target body, and names the move in its answer. Each file keeps its own state, tracked or local, and its `!` line moves to the target `files/.gitignore`. The old entry keeps its `**Promoted to:**` line. `promote --to-file` leaves the files where they are and says so in one line (builder's call, 2026-11-24).
- Commits: in a box with `commit: new-entries`, the commit of `add` or `edit` holds the tracked files it attached and `files/.gitignore`; `promote` names them in its commit line. In a box with `commit: batched` (`frictions`, `residuals`), the first slice attaches local files only and refuses `--track` with the reason, because the flush chain records entries only (`src/cli/boxes/batch.rs`). Builder's call, 2026-11-24; a follow-up can add tracked files to the chain.
- `close` leaves the files where they are.

### Calls of the builder (each open to the operator)

- **Ignore mechanism.** codescout writes `files/.gitignore` when it makes the folder: `*`, `!*/`, `!.gitignore`, and one `!<entry-key>/<file>` line for each tracked file. `!*/` is needed, because git cannot re-include a file whose parent folder is excluded. An agent sees the state with `git check-ignore` or with `show`.
- **Size.** A tracked file over 1 MB is refused, with the readme key that raises the cap. A local file has no cap.
- **Linked worktree (the operator, 2026-11-24).** A local file does not exist in a linked worktree, and git deletes it with the worktree. So a local attach in a linked worktree is refused, and the refusal prints the command to run in the main checkout. A tracked attach writes in the worktree and is committed on its branch, as every other box write there. Every verb then reads one root.
- **A box without the kind.** `add --kind memory` on a box whose readme does not list `memory` adds `memory` to `entry_kinds` and `anchored_kinds`, and the status `kept: deferred` when the box has no status of class `deferred`. The answer names each line it added (Iron Law 6: the readme edit can be undone).
- **First status.** A memory starts in the deferred status of its box, with `revisit_by` 90 days out, so it does not fill the hot view on the day it is written.

## Constraints

- Iron Law 1: one model for memory (entries) and one for files (the entry folder). This design adds no surface, mode or verb. It adds two flags (`--attach`, `--track`), one entry kind (`memory`) and one readme key (`memory_kinds`).
- Token economy: the open view lists memory titles only, and `show` lists files only for the entry asked.
- Shared checkout: a commit line that codescout prints names tracked files only.

## Left to the builder

- The cut of the memory list in the open view (how many titles, and the wording of the line that names the rest).
- The exact text of each answer and refusal.
- How `check` finds links to files in a body (a relative path that starts with `files/`).
- The tests, including one for each `check` finding and one for a local attach in a linked worktree.

## Follow-ups after approval

- The horizon entry and the friction get a `now` that points to this design. The index file of the horizon entry is replaced by the entry as index card.
