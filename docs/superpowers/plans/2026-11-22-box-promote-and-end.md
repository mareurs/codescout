# Box Promote and End (build step 1 of the lifetimes spec) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the core verbs `promote` and `end` for boxes that live in git, the terminal status `promoted` in the three stream readmes, and the `check` finding that keeps `promoted` honest; rename the frictions script verb `promote` to `admit` so the core name is free.

**Architecture:** `promote` and `end` join the `CORE` table of `src/cli/boxes/core.rs`, each in its own small module (`promote.rs`, `end.rs`) beside `write.rs`. `promote` reaches the target box through the target's own `add` path (the `DocDoor` seam of box core part 2) and closes the source with the part 2 `close`. `end` moves a stream folder under `streams/archive/`. Neither verb commits: both print the one pathspec `git` line, as `now`, `edit` and `close` do (Ruling 1).

**Tech Stack:** Rust (`src/cli/boxes/`, `src/librarian/lifecycle/`), Python verbs and their pytest files, the box readmes.

**Spec:** `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` (D2, D3, D4, build order step 1). Related, not built: `docs/superpowers/specs/2026-11-22-box-batched-commits-design.md`.

**Runs after** box core part 2 (`docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`) is on `experiments`: this plan consumes its `DocDoor`, `add`, `close` and its linked-worktree refusal. Task 1 (Python only) does not depend on part 2 and may land first.

## Recon (read 2026-11-22 at `experiments` `d5af50dfb`)

1. `CORE` (`src/cli/boxes/core.rs`) holds `check`, `find`, `help`, `list`, `show`; part 2 adds `add`, `now`, `edit`, `close`. `names::verbs` drops a script whose name is a core verb, and `names::shadowed` lists it: `.codescout/scripts/frictions/promote.py` would be shadowed and `box frictions check` would report it.
2. The commit step cannot commit what these verbs write. `commit_with` (`src/cli/boxes/commit.rs`) commits only files the run created, inside the one box folder; `refusal` rejects a path that `existed before the verb ran` and a path outside `dir`. A promotion changes an existing entry of the source box and creates one in another box; an end moves a whole folder. Spec D3 ("makes one commit by pathspec") and D4 ("commits the move") assume a capability that does not exist.
3. Part 2's `now`, `edit` and `close` print one `git commit … -- <path>` line and do not commit; every write verb is refused in a linked worktree (`refuse_box_write_in_a_worktree`, moved next to `DocDoor`).
4. The relation labels exist: `BACKWARD_LABELS = ["Promoted from", "Supersedes"]` in `src/librarian/lifecycle/relations.rs`; `**Promoted to:** [[key]]` is already a forward relation (test `labelled_lines_give_relations_and_other_lines_do_not`).
5. Stream placement exists: `ARCHIVE_DIR = "archive"` and `docs/trackers/streams/archive/<key>/…` is placed as an archived collection with the same key (`layout.rs`, test `archived_entries_and_archived_collections`). `Finding::StreamAllTerminal` fires only for a stream with at least one entry; `end` needs another condition (D4).
6. The three stream readmes declare: `residuals` `done`, `wontfix`; `work-streams` `done`, `dropped`; `context-migration` `done`. None declares `promoted`.
7. `promote.py` of `frictions` is named in `.codescout/scripts/frictions/check.py` (loads `promote.py`, lines 22–45), `docs/trackers/ledgers/frictions/readme.md` (lines 100, 111, 154, 160), `tests/test_box_frictions_promote.py` and `tests/test_box_frictions_check.py:4`. No line in `.codescout/system-prompt.md` or `.codescout/harness.md` names it (the spec says there is one; grep found none).

## Rulings made while writing this plan

- **Ruling 1: `promote` and `end` print the commit line and never commit.** Why: Recon 2. Spec D3 and D4 want a commit; the existing commit step proves ownership per run and per box folder, and the batched-commits design (not built) is where that proof is generalised. What it costs if wrong: the caller runs one more command; "half of a promotion is never committed alone" still holds because the one printed line names both files. Reopen when `codescout box flush` exists.
- **Ruling 2: `promote` writes the target first, then the source.** Why: the spec's constraint "a failure leaves the source unchanged". Cost: if the source write fails after the target write, an orphan target exists; the refusal names it and prints the one command that finishes the job by hand (`codescout box <source> close <entry> promoted`), because a second `promote` would hit the target's duplicate check.
- **Ruling 3: the root view lists a stream as "can end" only when it has at least one entry and all are terminal.** `end` itself accepts an empty stream (D4). Why: a box just made is not ready to end, and listing it is noise. Cost: an empty stream never shows in the report; it can still be ended by name.
- **Ruling 4: `scratch` parts of D4 (the second root, session liveness, removal) are step 3, not here.** `end` here acts on streams only and refuses a ledger.

## Global Constraints

- Every refusal prints one line with the reason and the next step: `NOT DONE — <reason>` (box core).
- `promote` leaves the source unchanged when the write to the target fails (spec Constraints).
- No mechanism removes a folder that holds a non-terminal entry (spec Constraints). `end` moves, it removes nothing.
- The core card stays within 800 bytes; `promote` and `end` are named in `codescout box help` (spec Constraints).
- Agent-facing text states the current situation only, with no history (`src/prompts/README.md`).
- `promoted` is a status class `terminal` that a readme must declare; `promote` refuses and names the line to add when the source readme does not (D2).
- `check` reports an entry with the status `promoted` and no `**Promoted to:**` line (D2).
- A write verb is refused in a linked worktree, naming the main checkout (part 2).

## Review Focus

1. A source whose readme lacks `promoted: terminal`: refused before any write, naming the line `promoted: terminal`.
2. The target write succeeds and the source write fails: the source is byte-identical, the refusal names the orphan target and the one finishing command.
3. A second `promote` of the same entry: refused because the source is terminal; no second target.
4. `end` on a stream with one entry file that does not parse: refused and the file is printed, because an unreadable entry cannot count as terminal.
5. `end` when `streams/archive/<key>` already exists, or from a linked worktree: refused, nothing moved.

---

### Task 1: Rename the frictions verb `promote` to `admit`

**Files:**
- Rename: `.codescout/scripts/frictions/promote.py` → `admit.py` (module docstring and the argparse description name `admit`).
- Modify: `.codescout/scripts/frictions/check.py` (loads `admit.py`; the module variable `promote` becomes `admit`, lines 22–62).
- Modify: `docs/trackers/ledgers/frictions/readme.md` (lines 100, 111, 154, 160: `promote` → `admit`; the verb list entry reads `admit`).
- Rename: `tests/test_box_frictions_promote.py` → `tests/test_box_frictions_admit.py` (`VERB_PATH`, line 1 docstring, line 113 module name, every `test_promote_*` → `test_admit_*`).
- Modify: `tests/test_box_frictions_check.py:4` (comment), the frictions box design (`docs/superpowers/specs/2026-11-21-frictions-box-design.md`) and the box core design (`docs/superpowers/specs/2026-11-21-box-core-verbs-design.md`, lines 91, 115 and 157 name `promote`): correct the verb name in both; run `grep -rl "frictions promote\|promote.py" docs/superpowers/specs` for any other spec, and leave plans and sealed evidence as they are.

**Interfaces:**
- Produces: `codescout box frictions admit <key>` with the behaviour `promote` has today (moves an `inbox` entry to `open` with the next `FR-N`; refuses until the four evidence parts are present; prints the commit and does not commit).

- [ ] **Step 1: Rename the test file and its functions first** (`git mv`), then run it. Expected: FAIL (`admit.py` not found).
  Run: `python3 -m pytest tests/test_box_frictions_admit.py -q` (16 tests pass under the old name today; `scripts/python-tests.py` takes a lane, not a file, and runs in the gate).
- [ ] **Step 2: `git mv` the script, then fix `check.py` and the readme lines.** The behaviour does not change.
- [ ] **Step 3: Run `python3 -m pytest tests/test_box_frictions_admit.py tests/test_box_frictions_check.py -q`.** Expected: PASS.
- [ ] **Step 4: Run `codescout box frictions check` and `codescout box frictions admit --help`.** Expected: check exits 0 with no `shadowed` finding for `admit`; help prints the usage line.
- [ ] **Step 5: Commit** `refactor(box): the frictions verb promote is renamed admit, so promote can be a core verb`.

### Task 2: The terminal status `promoted` and its `check` finding

**Files:**
- Modify: the readmes of `residuals`, `work-streams`, `context-migration`: add `  promoted: terminal` under `statuses:`.
- Modify: `src/cli/boxes/check.rs` (`Findings`, `findings`, `render_text`) and its tests.

**Interfaces:**
- Consumes: `relations::relations(text) -> Vec<Relation>` with `label` (`src/librarian/lifecycle/relations.rs`); `entry::class_of`; the folder loader that `check.rs` already uses. Confirm the names at Step 1.
- Produces: `Findings.promoted_without_target: Vec<String>` (entry keys), printed as `<key> has the status promoted and no **Promoted to:** line; add the line or set another status`. Part 2 Task 9 also adds a field to `Findings`; this task starts after part 2 is integrated, so there is no overlap.

- [ ] **Step 1: Scout `check.rs`** (`symbols` on `Findings` and `findings`), and write the real field and loader names in `## Outcome`.
- [ ] **Step 2: Write the failing tests** in `check.rs`:
  - `check_reports_a_promoted_entry_with_no_promoted_to_line`: a stream with an entry `status: promoted` and a body without the label → `findings.promoted_without_target == ["<key>"]` and exit 1.
  - `check_accepts_a_promoted_entry_with_a_promoted_to_line`: the same entry with `**Promoted to:** [[other]]` → empty.
  - `check_accepts_a_promoted_to_line_with_a_file_path`: `**Promoted to:** docs/x.md` → empty (the label counts, not the value).
  Run: `scripts/with-slot.sh cargo test --lib -- cli::boxes::check`. Expected: FAIL.
- [ ] **Step 3: Implement the finding.** An entry counts when its status word is `promoted` (the name `promote` writes, D2) and `relations` holds no relation labelled `Promoted to`; the file path case needs the label read as a line, so read the labelled line, not only `[[...]]` tokens.
- [ ] **Step 4: Add `promoted: terminal` to the three readmes; run `codescout box <key> check` for each of the three.** Expected: exit 0 (no entry has the status yet).
- [ ] **Step 5: Run the tests. Commit** `feat(box): promoted is a terminal status of the stream boxes and check reports a promoted entry with no target`.

### Task 3: Core `promote`

**Files:**
- Create: `src/cli/boxes/promote.rs`.
- Modify: `src/cli/boxes/core.rs` (`CORE` row `promote`, sorted), `src/cli/boxes/mod.rs` (dispatch), `tests/cli_box.rs`.

**Interfaces:**
- Consumes (declared in part 2; confirm each at Step 1): `DocDoor`, `LibrarianDoor`; the part 2 `add` path and `close` path; `read::resolve`; `text_fields`; the linked-worktree refusal function; `relations`.
- Produces: `pub fn promote(root: &Path, key: &str, args: &[String], json: bool, stdin: &mut dyn Read) -> Result<Outcome>`. Usage: `codescout box <key> promote <entry> (--to <box> | --to-file <path>) [--kind K] [--title T] [--text body -]`.

- [ ] **Step 1: Scout, then write the finding in `## Outcome`.** (a) How part 2's `close` writes its reason text: if it appends the text to the entry body, pass `**Promoted to:** [[<target key>]]` as that text; if not, write the line with the entry-body edit of part 2 `edit`. (b) Whether `add` returns the new key (the plan of part 2 says `codescout.box.add` returns it). (c) The bytes left in the card: after part 2 adds four rows, does `the card stays within 800 bytes` still hold with two more? If not, name the two verbs only in `ROOT_HELP` and say so.
- [ ] **Step 2: Write the failing tests** (names and assertions; fixtures are two small boxes in a temporary repository, as `tests/cli_box.rs` builds them):
  - `promote_writes_both_labels_and_sets_promoted`: after `promote e --to ledger`, the target body ends with `**Promoted from:** [[<source key>]]`; the source status is `promoted` and its body holds `**Promoted to:** [[<target key>]]`; `relations(target)` holds a relation labelled `Promoted from` with `is_backward == true`.
  - `promote_to_a_box_that_refuses_the_entry_leaves_the_source_byte_identical`: the target schema refuses the kind; the source bytes before and after are equal and the target folder is unchanged.
  - `promote_refuses_when_the_source_readme_does_not_declare_promoted_terminal`: the text contains `promoted: terminal`; nothing is written.
  - `promote_refuses_a_terminal_source_and_makes_no_second_target`.
  - `promote_to_file_records_the_path_and_writes_nothing_else`; `promote_to_a_missing_file_is_refused`.
  - `promote_to_the_same_box_is_refused`.
  - `promote_in_a_linked_worktree_is_refused_naming_the_main_checkout`.
  - `promote_prints_one_commit_line_naming_both_paths_and_commits_nothing`: `git log` is unchanged; the printed pathspec holds the source and the target path.
  - `a_failed_source_write_after_the_target_write_leaves_the_source_unchanged_and_names_the_orphan`: a `DocDoor` fake that fails on the close; the text names the target key and holds the line `codescout box <source> close <entry> promoted`.
  Run: `scripts/with-slot.sh cargo test --lib -- cli::boxes::promote` and `--test cli_box promote`. Expected: FAIL.
- [ ] **Step 3: Implement `promote`.** Order: parse and check everything that can refuse (source resolves and is not terminal; source readme declares `promoted: terminal`; target box loads; target is not the source's box); build the target entry with the caller's kind, title and body or the source's; write it through the target's `add` path (the target schema is checked there); then close the source with the label line (Ruling 2). With `--to-file`, check the file exists and skip the target write. Print the pathspec line for both files (Ruling 1).
- [ ] **Step 4: Run the tests. Run `codescout box frictions check`.** Expected: PASS; exit 0 (`admit` is no longer shadowed by a core `promote`).
- [ ] **Step 5: Commit** `feat(box): promote writes the target through its add path, closes the source and links both ends`.

### Task 4: Core `end` for streams, and the root report

**Files:**
- Create: `src/cli/boxes/end.rs`.
- Modify: `src/cli/boxes/core.rs` (`CORE` row `end`), `src/cli/boxes/mod.rs` (dispatch and the root view), `tests/cli_box.rs`.

**Interfaces:**
- Consumes: the folder loader; `entry::class_of`; `ARCHIVE_DIR`; the linked-worktree refusal; `Git::run` of `commit.rs` for the age of the last commit.
- Produces: `pub fn end(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome>`; usage `codescout box <key> end`. The root view gains `can end: <keys>` and `stuck: <key> (N open, no commit for D days)`.

- [ ] **Step 1: Scout how a folder is moved.** Does the door's `mv` (`src/librarian/tools/mv.rs`) move a collection folder with the readme and entries, and keep the catalog consistent? If yes, `end` calls it through `DocDoor`. If not, `end` uses `std::fs::rename` and prints `run codescout librarian reindex` as the next step. Write the answer in `## Outcome`.
- [ ] **Step 2: Write the failing tests:**
  - `end_on_a_stream_with_an_open_entry_refuses_and_prints_that_entry`; `…with_an_entry_file_that_does_not_parse_refuses_and_prints_it`.
  - `end_on_a_stream_with_every_entry_terminal_moves_it_and_every_key_still_resolves`: the folder is under `docs/trackers/streams/archive/<key>`, `key_of` of each moved path equals the key before, `load_collection_dir` of the new folder finds no problem.
  - `end_on_an_empty_stream_moves_it`.
  - `end_on_a_ledger_is_refused`; `end_with_an_existing_archive_folder_is_refused_and_moves_nothing`; `end_in_a_linked_worktree_is_refused`.
  - `end_prints_the_add_and_commit_lines_for_both_folders_and_commits_nothing`.
  - `the_root_view_lists_a_stream_with_all_entries_terminal_as_can_end_and_leaves_out_an_empty_one` (Ruling 3); `the_root_view_lists_a_stream_with_open_entries_and_no_commit_for_stale_after_as_stuck` (set the commit date with `GIT_COMMITTER_DATE`).
  Run: `scripts/with-slot.sh cargo test --lib -- cli::boxes::end` and `--test cli_box end`. Expected: FAIL.
- [ ] **Step 3: Implement `end`.** The condition is "no entry is non-terminal and no entry file failed to parse" (D4), not `StreamAllTerminal`. Move, then print `git add -A -- <old> <new>` and `git commit -m "docs(trackers): <key>: ended" -- <old> <new>` as separate lines (Ruling 1).
- [ ] **Step 4: Implement the root report** from the same condition and `stale_after_days`; keep the existing root text first.
- [ ] **Step 5: Run the tests. Commit** `feat(box): end moves a finished stream to streams/archive and the root view reports what can end`.

### Task 5: Teaching pass, integration and live run

**Files:** `.codescout/harness.md` (lines for `promote` and `end`, and the rename), `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md` (an `As built, step 1` note that states Ruling 1: D3 and D4 commit sentences are deferred), the residual entry on build steps, this plan's `## Outcome`.

- [ ] **Step 1: Teach.** One line each in `harness.md`; check `src/prompts/README.md` before touching a prompt surface and bump `ONBOARDING_VERSION` only for the slices it names.
- [ ] **Step 2: Rebase onto `experiments`; run `./scripts/gate.sh` once** (`docs/RELEASE.md` § Integrating a Branch into a Moving `experiments`: when the tip moves over code, rebase and gate again).
- [ ] **Step 3: Live run** in a throwaway repository under the scratchpad, with an isolated `LIBRARIAN_DB` (the temp-write guard refuses a root under `TMPDIR` against the real catalog): `box new worklog a`, `box new worklog b`, `box a add`, `box a promote <entry> --to b`, `box a end` (expect a refusal naming the open entries), close the rest, `box a end`. Write what ran, what differed and what stays open in `## Outcome`.
- [ ] **Step 4: `git merge --ff-only`;** do not push. Then run `python3 -I scripts/gate_runs.py --kind linked` and add the count to the gate decision entry.

## Not verified

- Whether `doc mv` moves a collection folder (Task 4 Step 1).
- How part 2's `close` carries its text (Task 3 Step 1).
- The card's byte room after part 2 (Task 3 Step 1).
- That `TerminalInLiveDir` does not fire for a terminal stream entry in the live folder (the `residuals` box has such entries today and checks clean, which suggests it is ledger-only; Task 2 Step 4 runs the three checks).
- The interplay with the batched-commits design: `promote` and `end` print lines now; whether they join a batch is that design's call.

## Outcome

**Task 1 done (2026-11-22)** in `8f9748106` on `experiments` (patch-id `c2a3ff1c7dde67ebc7870d3c312e32eb619a9679`; local, not pushed). Gate green on the rebased branch (FMT, CLIPPY, LEAN and DEFAULT exit 0, Python 2342 passed). RED first: `admit.py` not found. `codescout box frictions help admit` prints the usage.

- **Differed from the plan, Step 4:** `codescout box frictions check` exits **1**, not 0. The cause is a data finding that the main checkout shows before this change: `2026-11-21-codescout-box-key-verb-help-prints-the-help-of-box-and-a is fixed-verified and has no FR-N`. It is not a rename effect and was not touched.
- **Differed from the plan, files:** the verb text changed too (`promoted` → `admitted` in the output, the refusal and the module docstring, which is the box description); no test asserted those texts except the docstring line.
- **Left as it is:** the batched-commits spec (another session) still says `frictions promote` as an example (line 90); the plans, the lifetimes spec and a residual entry name the old verb as the thing renamed.
- **Confirms Recon 2:** `docs/superpowers/specs/2026-11-21-frictions-box-design.md` (the "Retracted" bullet) already records that the box commit step is built for new files only (`refusal`, `commit_with`), which is the reason for Ruling 1.

**Tasks 2 to 5 done (2026-11-22)** on `experiments` (local, not pushed): Task 2 `e4c389e4e` (patch-id `f385d0120b61cc7710d84449bfa9a09d606aa5e9`), Task 3 `8249a6427` (`080974488c076f2ce08329ac32aba7911a4b6395`), Task 4 `2755512f5` (`e7b0339536c273e7919939c9bca8485c5b750f13`), a one-line text fix `19b9e87bb`; the four together: `a81e63f6cb3bbf0694aabb5ebf7338ef248cbf12`. Gate green on the rebased branch (FMT, CLIPPY, LEAN and DEFAULT exit 0, Python 2455 passed); the tip then moved by docs only, and the text fix was run with the `end` unit tests and the `cli_box` end tests.

Each task had an implementer, an Opus review (spec, quality, architecture) and a scoped re-review of each fix round. Findings that changed the code: the orphan hint of `promote` did not run as printed (now the JSON form of `close`); `end` skipped the door's archive guard on a fixed bug with no fix pair; `end` said the catalog is stale until a reindex (false, see below).

- **Task 2:** `Findings.promoted_without_target` reads the entry text and `relation_labels`; the label counts, not its value (a file path is a target). Mutation: changing the status word the check looks for turns three tests red.
- **Task 3, Step 1 answers:** `close` writes its reason as a `## Closed` section, so the reason `**Promoted to:** [[<key>]]` gives the line `check` reads; the target is written through `file_entry` (no commit), never through `write::file`, which commits the target alone (Ruling 1); the one printed line names both files through `commit_line`, which box timeline made a list of paths. `--to-file` takes an existing file inside the repository and records its repo-relative path.
- **Task 4, Step 1 answer:** the door's `move` moves one file by id, not a folder; `end` renames the folder (atomic, under the write lock). The review proved the catalog claim of the plan wrong: the artifact id is `sha256(absolute path)`, so a reindex makes new empty rows and the old rows keep the events, links and vectors; each moved file needs `doc(action="graft")` after a reindex. `end` says so and counts the rows and their events; it does not re-key the rows (follow-up, below).
- **Differed from the plan:** the card cap is 1150 bytes and the card text is about 1000 (operator, 2026-11-22), with one line each for `promote` and `end` and a line that says which verbs print a commit line; the root view reports `stalled:` (not `stuck:`), because batched commits took `stuck` for paths that are pending; `end` also refuses an entry with an unreadable file, a nested or second readme and a fixed or mitigated bug with no fix pair; harness.md and system-prompt.md name the fifteen verbs (a test holds the count).
- **Live run** (real binary, scratch repository, isolated `LIBRARIAN_DB`): `box new worklog a` and `b`; two adds; `promote` of an entry filed the same day with its own title is refused (see below); with `--title` it files the target in `b`, sets the source `promoted` with the `**Promoted to:**` line, and prints one commit line for both files; `check` of both boxes is clean; `end` of `a` refuses while an entry is open and names it; after `close` it moves the folder, prints the two git lines and `3 files moved; 3 have a catalog row, 2 of those with events`; the printed lines commit the move; a stream never committed prints only the new path. One defect found and fixed: `has 2 entries that is not closed`.

**Open after this plan:**
- **Re-key the catalog rows in `end`:** a shared function of `mv.rs` (upsert the new id, re-file the vectors, graft the history) used under the same lock would make `end` leave no orphan rows; without it each ended stream needs one graft per file (74 stream rows carry 71 events today).
- **Same-day key collision:** a source filed today and promoted today with its default title gets the same repository-wide key and the door refuses it; the hint prints the command with `--title`. A key suffix in `doc(create)` would be the structural fix and changes key derivation for every writer.
- **`promote` and `end` in a `commit: batched` box** print the commit line and record nothing for `codescout box flush`.
- Review notes not done: the close body transform can still fail after the target is written (M4); `Refusal` and `refused` could move to their own module now that two verbs use them (M5); `promote` sets no target fields (M7).
- `codescout box frictions check` exits 1 on a data finding that is older than this plan (Task 1).
