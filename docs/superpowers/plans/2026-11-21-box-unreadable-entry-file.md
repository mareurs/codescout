# Box: an unreadable entry file does not close the box — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax.

**Goal:** One entry file that is not UTF-8 no longer makes `list`, `show`, `find`, `check` and the open view refuse the whole box. Each of them reads the rest of the box and says which file it did not read and why. Writers stay strict.

**Decision (the operator, 2026-11-21): option B of the bug file.** Bug file: `docs/issues/2026-11-21-one-entry-file-that-is-not-utf-8-makes-list-show-find-and-check-refuse-the-whole-box.md` (read it first).

**Architecture:** A new function `load_collection_lenient` next to `load_collection` in `src/librarian/lifecycle/collection.rs`. It shares the loading code with `load_collection` through one private function with a mode. In lenient mode an entry file that cannot be read goes into the tree with empty text, so the existing `LifecycleTree` lists it in `unparsed` (`tree.rs:265-267`), and its path and reason go into a new field `unread` of `LoadedCollection`. `load_collection` is not changed in behavior: it still refuses. `doc create` (`src/librarian/tools/create_lifecycle.rs:217`), `src/cli/trackers.rs` and `src/cli/boxes/run_verb.rs` keep using it.

**Spec:** `docs/superpowers/specs/2026-11-21-box-core-verbs-design.md`. Earlier plans: `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md` and `...-box-core-part-1-residuals.md`. Memory topic `research/box-core-part-1-deferred-20261121` lists the open minors.

## Global Constraints

- **Writers stay strict.** `load_collection` keeps refusing a collection when any file is unreadable; `doc create`, `src/cli/trackers.rs`, `run_verb.rs` and `commit.rs` must not call the lenient function. A writer that cannot see a file cannot check key uniqueness (bug `2026-11-14-lifecycle-create-checks-key-uniqueness-then-writes-...`). A test pins this (Task 1).
- **Only entry files are tolerated.** An unreadable readme (the folder index, `is_folder_index`) or an unreadable file in another role still fails the load, as today.
- **A tolerated file is never silent.** Every read verb names the file and the reason, in text and in `--json`. A box with an unread file reads as incomplete: `list` and `find` say how many files they did not read; `check` reports it as a finding and exits 1.
- **Agent-facing text states the current situation only**, with no history words ("was", "formerly", "no longer").
- **Reproduce first, test first, one item at a time.** If a step is not real as written, report that and skip it. Run targeted tests with `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(<name>)'` from the worktree. Never run `./scripts/gate.sh`: the controller runs it.
- Commit with the shared-checkout sequence in `docs/conventions/shared-checkout-commit-sequence.md`, only the paths of the task.
- Do not edit `src/cli/boxes/mod.rs` unless a step names it; do not edit `.codescout/harness.md`.

## File structure

| File | Task | Change |
|---|---|---|
| `src/librarian/lifecycle/collection.rs` (+ `collection/tests.rs`) | 1 | `Unread`, `LoadedCollection.unread`, `load_collection_lenient`, shared private loader |
| `src/cli/boxes/read.rs` | 2 | `list`, `show`, `find` use the lenient loader and print the unread files; the test that pinned the refusal is rewritten; two deferred test items |
| `src/cli/boxes/check.rs` | 3 | `findings` uses the lenient loader; `Findings.unread` |
| `src/cli/boxes/open.rs`, `src/cli/hot_view.rs` | 3 | the open view and the hot view use the lenient loader |
| `tests/cli_box.rs` | 3 | one end-to-end test through the binary |

---

### Task 1: the lenient loader

**Files:** `src/librarian/lifecycle/collection.rs`, `src/librarian/lifecycle/collection/tests.rs`.

- [ ] **1a. Tests first** (in `collection/tests.rs`, with the existing helpers; see how `Unreadable` is tested today near line 167 and 188):
  - `load_collection_still_refuses_a_collection_with_an_unreadable_entry_file` (the strict path is unchanged: `CollectionLoadError::Unreadable` naming the file).
  - `load_collection_lenient_reads_the_rest_of_a_collection_with_an_unreadable_entry_file`: a box with two good entries and one file holding the bytes `\xff\xfe` in its body; the load is `Ok`, the two good entries are in `entries`, the bad file's path is in `node().unparsed`, and `unread` holds `{rel_path, reason}` for it (the reason is the one `Unreadable` would have carried, with the checkout root made portable as today).
  - `load_collection_lenient_still_refuses_an_unreadable_readme`.
  - `load_collection_lenient_has_no_unread_files_when_all_read` (`unread` empty).
  See them fail (compile errors count as the first red: say so in the report).
- [ ] **1b. Implement.** Add `pub struct Unread { pub rel_path: String, pub reason: String }` and `pub unread: Vec<Unread>` on `LoadedCollection` (empty for the strict loader). Make `read_docs` take a mode and return the unread list; in lenient mode an unreadable `.md` that is not a folder index becomes `DocInput { rel_path, text: String::new() }` plus an `Unread`. `NotFound` stays a skip. Share the body of `load_collection` and `load_collection_dir` through one private function; add `pub fn load_collection_lenient(root, key)`. Check that `LifecycleTree::build` puts an empty-text entry file in `unparsed` and does not add a second problem for it; if it adds one, say what it adds in the report.
- [ ] **1c.** Grep every constructor and pattern of `LoadedCollection` in the repo (a new field breaks struct literals) and fix them.
- [ ] **Run:** the new tests, then `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(lifecycle::collection)'` and `-E 'test(create_lifecycle)'`. Report the commands and the last lines.
- [ ] **Commit** the two files.

---

### Task 2: `list`, `show`, `find`

**Files:** `src/cli/boxes/read.rs`.

- [ ] **2a.** `list`, `show` and `find` call `load_collection_lenient`. Reproduce first with a fixture box that holds one non-UTF-8 entry file (there is one in the test `find_on_a_box_that_holds_a_file_that_is_not_utf8_is_not_shown`).
- [ ] **2b. `list`:** the other entries are listed. The footer says `1 file not read` (plural `files`) and names each file with its reason; `--json` has an `unread` array of `{path, reason}` next to the existing `unparsed`. Exit 0 as today. Look at how the footer prints `unparsed` today (about line 305) and make the two notes agree; the unread file is also in `unparsed`, so say it once, with the reason.
- [ ] **2c. `show`:** a box with an unread file shows the entries it can. Asking for the unread file's entry gives a refusal that says the file was not read and why, not "no entry". The usual entries show as before.
- [ ] **2d. `find`:** the unread file is not searched. The scope line counts it in `N file(s) not read`, added to the files that changed after the load (the count that exists today), and names each unread file with its reason.
- [ ] **2e. Rewrite the test** `find_on_a_box_that_holds_a_file_that_is_not_utf8_is_not_shown`: its premise (the loader refuses the box) changes. It now asserts that `find` answers, finds a needle in the good entry, and says `1 file not read`. Fix the comment at the old line that says the `file not read` count is only for a file that changed after the load.
- [ ] **2f. Deferred test items** (same file): add a fixture without `--status` whose terminal count and archived count differ (2 terminal, 1 archived; assert text footer and `--json` `hidden`); correct the comment in `clipped_cuts_between_characters_and_keeps_the_ellipsis_rule_at_the_boundary` (with `max = 4` the cut falls after the combining mark) and add a case with `max = 3` that pins that the cut counts characters, not graphemes.
- [ ] **Run:** the new tests, then `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(read::)'`. Report the commands and the last lines.
- [ ] **Commit** `src/cli/boxes/read.rs`.

---

### Task 3: `check`, the open view, the hot view, one end-to-end test

**Files:** `src/cli/boxes/check.rs`, `src/cli/boxes/open.rs`, `src/cli/hot_view.rs`, `tests/cli_box.rs`.

- [ ] **3a. `check`:** `findings` calls `load_collection_lenient`. `Findings` gets `unread: Vec<String>` (`<path>: not read: <reason>`), `is_empty` counts it, so `check` reports it and exits 1. Look at how `problems` and `log_disagreements` print and where the exit code is decided (`check_box` and its callers); the new lines print in the same block. Tests first in `check.rs`: a box with an unread file has a non-empty `Findings` that names it; a clean box is unchanged.
- [ ] **3b. The open view** (`open_box`, and the per-box load in the root view near `open.rs:323`) and **`hot_view::evaluate`** (`src/cli/hot_view.rs:84`) call the lenient loader. `hot_view::evaluate` is read-only; check its callers (`open.rs:109`, `mod.rs:935`, the `hot-view` command) and say in the report that none of them writes. The open view says, in one line after the statuses line, `1 file not read: <path>`. The root view's per-box row keeps its form (decide the smallest change, report it).
- [ ] **3c. One end-to-end test** in `tests/cli_box.rs` through the binary: a box with one non-UTF-8 entry; `box <key> list` exits 0 and names the file; `box <key> check` exits 1 and names it; `box <key> show <good entry>` shows it; a **writer** is still strict — `codescout call doc` with `action: create` into that collection refuses (look at how `tests/` already drive `doc create` into a collection; if a writer through the CLI is hard to drive, test `create_lifecycle`'s load refusal at the unit level and say so).
- [ ] **Run:** the new tests; `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(boxes::) | test(hot_view) | binary(cli_box)'`. Report the commands and the last lines.
- [ ] **Commit** the four files.

---

## Not in this plan

- `box nope --help` exits 0 with the card; `l help show --help` records `["help","show"]`; the two renderers of `box --help`; a collection named `help` cannot be opened; the four functions that re-classify one call (`mod.rs`). Part-2 prerequisites. Cosmetic `find` limits (`to_lowercase`, the tokens `--all` and `--json`).
- A lenient read for writers. A writer must see every file.
