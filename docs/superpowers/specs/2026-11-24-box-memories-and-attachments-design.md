---
anchors:
- src/cli/boxes/files.rs#attach sha256:b1f103bfd7b643a8be146e25583be6aa44da40be207f6104311ec52233ea127f
- src/cli/boxes/files.rs#ensure_hidden_ignored sha256:70eeb21c6d219ad5c4e3f336c53a6bc39a792edfc2811d82a521e5bd6b471d55
- src/cli/boxes/files.rs#hidden_in_worktree sha256:39cebfc6eab015dede7a638e0978b2afa2cc53107bc3dfca611d9c957af35dfd
- src/librarian/lifecycle/layout.rs#place sha256:8ca4c387dca62cd0ad4e6eaa86b5d3f84d41873097dbb71c2d00086409720203
- src/librarian/lifecycle/schema.rs#KEY_MEMORY_KINDS sha256:48bbd6d43b6e9f625d4d40785bb67d07fd3ac3c532021ec67ff274ab338a2510
---

# A box holds its memories and the files of its entries

Date: 2026-11-24. Status: approved by the operator on 2026-11-24; revised the same day for the `.hidden` folder (commit by default, `--hidden` the exception), at the operator's direction.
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
- A file is committed by default. One flag, `--hidden`, keeps a file local (the operator, 2026-11-24).
- `check` finds a file folder with no entry, and a link in a body to a file that is missing.
- `promote` and `end` keep the files with their entry.

Non-goals:
- A second memory store. The topic store and its move into boxes stay as the ADR describes.
- A list of the memories of other boxes in the open view. The operator chose links only (2026-11-24): a box that cites a memory from another box does not show it in its own open view.
- A check of links across boxes. `check` reads one folder today; the horizon entry `box-to-box-edges-are-relation-lines-in-the-readme` owns that gap.
- An index file of scripts. The entry that owns a script is its index card.
- New rules for verbs. A file in a box folder is never a verb, and the verb rules (test, door) do not apply to it.

Anti-goals:
- A file below `.hidden/` is never committed, and never staged by a commit line that codescout prints.
- No new core verb, and no second way to attach a file.
- No file is committed without the agent being told: every answer of an attach says `committed` or `hidden` for each file.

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

- An entry owns two folders in its box folder, and the path says whether git keeps a file:
  - `files/<entry-key>/` holds the tracked files. They are committed with the box.
  - `.hidden/<entry-key>/` holds the local files. They are never committed (the operator, 2026-11-24).
- The folders themselves are the list of the files: the entry has no frontmatter field for them, and no file lists which ones are tracked.
- The body of an entry may link a file by its relative path, for example `files/<entry-key>/migrate.py` or `.hidden/<entry-key>/scan.pdf`.
- `codescout box <key> add --attach <file>` and `codescout box <key> edit <entry> --attach <file>` copy the file into `files/<entry-key>/`, where it is committed. With `--hidden`, they copy it into `.hidden/<entry-key>/`, where it is never committed (the operator, 2026-11-24: commit is the default, `--hidden` the exception). The answer says in one line where each file went, `committed` or `hidden`. `--attach` may repeat, and `--hidden` applies to every `--attach` of the call. `edit <entry> --attach <file>` with no other change is a valid edit.
- There is no readme key that turns the default around: one default for every box.
- `.hidden/` is also the operator's private space. A file placed there by hand, outside any `<entry-key>/` folder, is allowed and is never a finding.
- To remove a file, delete it. To change the state of a file, move it between `files/<entry-key>/` and `.hidden/<entry-key>/`.
- `show <entry>` lists the files of the entry with their size and `committed` or `hidden`, the words of the attach answer. The hot view does not list them.
- Run a script with `codescout py <path>`, as any other script of the repository.

### The `.hidden` convention

- One line in the root `.gitignore`, `.hidden/`, ignores every `.hidden` folder of the repository, in every box.
- The harness adds the line when it is missing, at two moments: `box new` (and so the skeleton step, which makes the root ledger through `make_box`), and the first `--attach --hidden` of a repository. The answer names the line, and the commit line that it prints names `.gitignore`. This overrides the anti-goal "never edits `.gitignore`" of `docs/superpowers/specs/2026-11-24-box-skeleton-first-call-design.md` for this one line, at the operator's request of 2026-11-24.
- `codescout box <key> check` reports a box whose `.hidden/` git does not ignore (`git check-ignore`), and names the line to add. A file placed in `.hidden/` by hand before the line exists is then visible to `git status`, and the finding says so.

### What the commands do with the folder

- The loader skips `files/` and `.hidden/` in a collection folder: no file below them is an entry, and no file below them is refused. Two walks reach a box folder, and both need it: `list_files` (`src/librarian/lifecycle/collection.rs:198`) walks the disk and gives every file to `place()` (`src/librarian/lifecycle/layout.rs:108`), which refuses a name that does not end in `.md`. The git scan (`scan::list_paths`) lists only `*.md` files that git does not ignore, so it never sees `.hidden/`.
- The paths below `files/` are not documents: the git scan (`scan::list_paths`) drops the paths that `place()` skips, so a committed `notes.md` or `readme.md` below `files/` takes no repo-wide key and blocks no box key (builder's call, 2026-11-24). A rule in code, not a `key-space.toml` line: it is exact (a `globset` `*` crosses `/`, so a glob would also exclude a box keyed `files`), and it holds in every repository with no config line. `.hidden/` needs nothing, because git ignores it.
- `check` reports a folder `files/<name>/` whose `<name>` is no entry of the box, and a link in the body of a live entry to a file below `files/` that does not exist. A link to a missing file below `.hidden/` is a note, `not on this machine`, not a finding, because a local file exists on one machine only. Links in entries of a terminal status are not checked, so a promoted or closed entry keeps its old links without a finding.
- `end` moves the stream folder, so `files/` and `.hidden/` move with it. Nothing to add.
- `promote` moves `files/<old-key>/` and `.hidden/<old-key>/` to the same folders under `<new-key>` in the target box, rewrites `files/<old-key>/` and `.hidden/<old-key>/` in the target body, and names the move in its answer. Each file keeps its state, because the folder carries it. The old entry keeps its `**Promoted to:**` line. `promote --to-file` leaves the files where they are and says so in one line (builder's call, 2026-11-24).
- Commits: in a box with `commit: new-entries`, the commit of `add` holds the tracked files it attached. `edit` commits nothing today and prints a git line; that line names the tracked files it attached, and so does the commit line of `promote`. In a box with `commit: batched` (`frictions`, `residuals`), the flush chain records entries only (`src/cli/boxes/batch.rs`), so an attach writes the file, leaves it out of the flush, and prints the git line that commits it, as `edit` does. Builder's call, 2026-11-24: refusing the default attach in two boxes would surprise an agent; a follow-up can add the files to the chain.
- `close` leaves the files where they are.

### Calls of the builder (each open to the operator)

- **Size.** No file is refused for its size, because the operator wants to commit a PDF when they choose. `check` notes (a note, not a finding) each file below `files/` over 5 MB, and names `--hidden` as the way to keep such a file out of git.
- **Linked worktree (the operator, 2026-11-24).** A local file does not exist in a linked worktree, and git deletes it with the worktree. So an `--attach --hidden` in a linked worktree is refused, and the refusal prints the command to run in the main checkout. An attach without `--hidden` writes in the worktree and is committed on its branch, as every other box write there. Every verb then reads one root.
- **A box without the kind.** `add --kind memory` on a box whose readme does not list `memory` adds `memory` to `entry_kinds` and `anchored_kinds`, and to `memory_kinds` when the box lists its own, and the status `kept: deferred` when the box has no status of class `deferred`. The answer names each line it added (Iron Law 6: the readme edit can be undone).
- **First status.** A memory starts in the deferred status of its box, with `revisit_by` 90 days out, so it does not fill the hot view on the day it is written.

## Constraints

- Iron Law 1: one model for memory (entries) and one for files (the entry folder). This design adds no surface, mode or verb. It adds two flags (`--attach`, `--hidden`), one entry kind (`memory`), one readme key (`memory_kinds`) and one convention: the folder `.hidden/`, which one root `.gitignore` line ignores. The convention costs a line that the harness writes in a file the operator owns; it is worth it because the path then says whether a file is committed, and no list of tracked files can go stale.
- Token economy: the open view lists memory titles only, and `show` lists files only for the entry asked.
- Shared checkout: a commit line that codescout prints names tracked files only.

## Left to the builder

- The cut of the memory list in the open view (how many titles, and the wording of the line that names the rest).
- The exact text of each answer and refusal.
- How `check` finds links to files in a body (a relative path that starts with `files/`).
- The tests, including one for each `check` finding and one for a local attach in a linked worktree.

## Follow-ups after approval

- The horizon entry and the friction get a `now` that points to this design. The index file of the horizon entry is replaced by the entry as index card.
