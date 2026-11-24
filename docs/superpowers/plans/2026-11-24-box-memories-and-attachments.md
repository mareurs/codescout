# Box memories and entry files Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A box holds memory entries that its open view lists by title, and any entry owns committed files in `files/<entry-key>/` and local files in `.hidden/<entry-key>/`.

**Architecture:** The lifecycle layout learns two reserved subfolders of a collection (`files/`, `.hidden/`), so every walk skips them and no scan keys them. The readme schema gets `memory_kinds`, and the open view lists those entries. A new module `src/cli/boxes/files.rs` owns the files of an entry: attach, list, move, the `.hidden/` ignore line and the `check` findings. `add`, `edit`, `show`, `check`, `promote` and `box new` call it.

**Tech Stack:** Rust (the `codescout` crate), git through `std::process::Command` (the `git` helper of `src/cli/boxes/open.rs:299`).

**Spec:** `docs/superpowers/specs/2026-11-24-box-memories-and-attachments-design.md` (approved 2026-11-24, revised the same day). Read it first: it holds the reasons, the operator's decisions and the anti-goals.

## Global Constraints

- The two folder names, exactly: `files` and `.hidden`, each directly under a collection folder (`<collection_dir>/files/<entry-key>/…`, `<collection_dir>/.hidden/<entry-key>/…`).
- An attach copies into `files/<entry-key>/` by default (committed). `--hidden` copies into `.hidden/<entry-key>/` (never committed). There is no `--track` flag and no readme key that changes the default.
- The root `.gitignore` line is exactly `.hidden/`, on its own line.
- Every attach answer names each file with the word `committed` or `hidden`; `show` uses the same two words.
- No size cap. `check` notes (not a finding) a file below `files/` over 5 MB: `5 * 1024 * 1024` bytes.
- An `--attach --hidden` in a linked worktree is refused before anything is written, and the refusal names the main checkout (`LinkedWorktree::main`).
- The open view lists at most 20 memory titles; the cut line names `codescout box <key> find`.
- A memory added with no `--status` starts in the first status of class `deferred` that the readme declares, with `revisit_by` = today + 90 days.
- No new core verb. The card (`codescout box help`) and `.codescout/harness.md` describe `--attach` and `--hidden`.
- Agent-facing text states the current situation only: no "was", "formerly", "now also".
- Commit by pathspec after `git diff --cached --name-only` (docs/conventions/shared-checkout-commit-sequence.md, step 4). End each message with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Before the branch is done: `./scripts/gate.sh` passes.

## Review Focus

1. A committed `files/<k>/readme.md` or `files/<k>/notes.md` must not create a key problem. The pre-commit key gate and the derived index list files on their own; a filter in `scan::list_paths` alone would leave them keyed. Test in Task 1.
2. An `--attach` that cannot complete must not leave half an add: a missing source, a directory, a link to a folder, or a destination name that exists with other bytes is refused before the entry is filed. Same bytes is a no-op with a note. Tests in Task 5.
3. A root `.gitignore` with no final newline, or one that negates `.hidden` (`!.hidden/`): the line goes on its own line, and the decision comes from `git check-ignore`, not from reading the file. Tests in Task 4.
4. A promote rewrites only the exact prefixes `files/<old-key>/` and `.hidden/<old-key>/`, never `files/<old-key>-2/`. Test in Task 9.
5. A batched box (`commit: batched`): the attach writes the file, keeps it out of the flush record, and prints the git line; the flush must not try to commit it. Test in Task 5.

---

### Task 1: The lifecycle layout skips `files/` and `.hidden/`

**Files:**
- Modify: `src/librarian/lifecycle/layout.rs` (`place`, L108-143; new constants beside `ARCHIVE_DIR`, L14)
- Modify: `src/librarian/lifecycle/scan.rs` (`list_paths`, L129-157)
- Modify: `src/cli/key_gate.rs` (`list_md_in_index`, L163: the pre-commit key gate lists the whole index, so a committed `files/<k>/readme.md` would take a key there; drop the paths for which `entry_files_of` is `Some`, and add a test beside the gate's others)
- Modify: each of these listings that feeds a key or the index: `src/librarian/identity/census.rs`, `src/librarian/derived/reader.rs`, `src/librarian/lifecycle/table.rs`, `src/librarian/lifecycle/anchor.rs`, `src/librarian/lifecycle/timeline/load.rs`, `src/librarian/frontmatter.rs`, `src/librarian/tools/delete.rs` (each has one `"ls-files"` call; read each and apply the filter where its result reaches `key_of`, the catalog or the derived index; say in the commit message which ones did not need it and why)
- Test: in-module tests of `layout.rs`, `tree.rs`, `scan.rs`, `census.rs`

**Interfaces:**
- Produces: `pub const FILES_DIR: &str = "files";`, `pub const HIDDEN_DIR: &str = ".hidden";`, `pub fn entry_files_of(rel_path: &str) -> Option<EntryFilesPath>` in `layout.rs`, with `pub struct EntryFilesPath { pub collection_dir: String, pub hidden: bool, pub entry_key: Option<String>, pub rest: String }` (`entry_key` is `None` for a file directly in `files/` or `.hidden/`; `rest` is the path below `<entry-key>/`, or the file name when `entry_key` is `None`).
- Produces: `place()` returns `None` for any path that `entry_files_of` returns `Some` for.

- [ ] **Step 1: Write the failing tests** in `layout.rs`:
  - `place_skips_the_files_and_hidden_folders_of_a_collection`: `place("docs/trackers/ledgers/bugs/files/2026-11-24-x/a.pdf")`, `…/files/2026-11-24-x/notes.md`, `…/.hidden/2026-11-24-x/scan.pdf`, `…/.hidden/loose.txt` and `docs/trackers/streams/archive/s/files/k/a.py` are all `None`. `place("docs/trackers/ledgers/files/readme.md")` (a box keyed `files`) is still `Some(Ok(_))` with role `CollectionReadme`.
  - `entry_files_of_names_the_box_the_entry_and_the_state`: for `docs/trackers/ledgers/bugs/files/k/sub/a.py` → `collection_dir == "docs/trackers/ledgers/bugs"`, `hidden == false`, `entry_key == Some("k")`, `rest == "sub/a.py"`; for `…/bugs/.hidden/loose.txt` → `hidden == true`, `entry_key == None`, `rest == "loose.txt"`; for `docs/issues/x.md` → `None`.
  - In `tree.rs`: `a_box_with_entry_files_has_no_tree_problem`: `LifecycleTree::build` over a readme, one entry and `files/<k>/a.pdf` + `.hidden/<k>/b.pdf` gives no `problems` and one entry.
- [ ] **Step 2: Run them to see them fail.** Run: `scripts/with-slot.sh cargo test --lib place_skips_the_files_and_hidden entry_files_of a_box_with_entry_files`. Expected: FAIL (`FILES_DIR` not defined).
- [ ] **Step 3: Implement** the constants, `entry_files_of` and the early `return None` in `place()` (it must run before the `.md` check, which today returns `NotMarkdown`). The first segment below the collection folder decides; use `collection_depth`.
- [ ] **Step 4: Write the failing key test** in `census.rs` (or the module that the key gate calls): `a_committed_markdown_file_below_files_takes_no_key`: a git repo with a box and a committed `docs/trackers/ledgers/b/files/k/readme.md`; the census reports no key `k` from that file and no duplicate. Run it; expected FAIL.
- [ ] **Step 5: Implement** the filter `entry_files_of(p).is_none()` in `list_paths` and in each listing named above that feeds keys or the index. Run all tests of Steps 1 and 4: PASS. Run `scripts/with-slot.sh cargo test --lib lifecycle`: PASS.
- [ ] **Step 6: Commit** the changed files: `feat(lifecycle): files/ and .hidden/ of a collection are entry files, not documents`.

### Task 2: The readme key `memory_kinds`

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`CollectionSchema`, L119-126; `KEY_ANCHORED_KINDS`, L236; `SCHEMA_KEYS`, L239; `parse_anchored_kinds`, L458; the build at L605-642)
- Modify: `docs/trackers/ledgers/laws/readme.md` (frontmatter: `memory_kinds: [law, gotcha]`)
- Test: `schema.rs` tests (use the existing `laws(...)` helper)

**Interfaces:**
- Produces: `pub memory_kinds: Vec<String>` on `CollectionSchema`; `pub const KEY_MEMORY_KINDS: &str = "memory_kinds";` as `SCHEMA_KEYS[17]` (the array becomes `[&str; 18]`); `pub fn memories(&self) -> Vec<&str>`, which returns `memory_kinds` when the readme lists any, else `["memory"]`.

- [ ] **Step 1: Write the failing tests**, copying the four `anchored_kinds` tests: `memory_kinds_are_read_and_absent_is_empty` (`[law, gotcha]` → `["law","gotcha"]`), `a_memory_kind_the_box_does_not_declare_is_malformed_naming_it_and_the_declared_kinds`, `memory_kinds_that_is_not_a_list_of_strings_is_malformed` (same bad values as L834), `memories_defaults_to_memory` (absent → `["memory"]`), and `SCHEMA_KEYS[17] == "memory_kinds"`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib schema::`. Expected: FAIL.
- [ ] **Step 3: Implement** the field, key and method; parse with the same validation as `parse_anchored_kinds` (share the body: one function that takes the key name).
- [ ] **Step 4: Run** the schema tests: PASS. Run `codescout box laws check` with a binary built from the branch (`cargo run -- box laws check`): no finding about `memory_kinds`.
- [ ] **Step 5: Commit** `schema.rs` and the laws readme: `feat(schema): memory_kinds names the kinds a box lists as its memories`.

### Task 3: The open view lists the memories, and `add --kind memory` is lenient

**Files:**
- Modify: `src/cli/boxes/open.rs` (`open_box`, L134-294: text after `hot.stdout`, before the readme; JSON key `memories`)
- Modify: `src/cli/boxes/write.rs` (`file`, L725: before `file_entry_in`)
- Test: `open.rs` tests and `write.rs` tests (existing helpers of `src/cli/boxes/tests`)

**Interfaces:**
- Consumes: `CollectionSchema::memories()` (Task 2); `EntryMeta { entry_kind, title, status, .. }`; `schema.statuses` (`StatusClass`).
- Produces: `fn memory_rows(loaded: &LoadedCollection) -> Vec<(String, String)>` in `open.rs`: `(key, title)` of each entry of the box folder that is not archived, whose status class is not `Terminal`, and whose `entry_kind` is in `memories()`, in key order.

- [ ] **Step 1: Write the failing tests** in `open.rs`:
  - `the_open_view_lists_the_memories_by_title_after_the_hot_view`: a box with kinds `[note, memory]`, two live `memory` entries, one closed `memory` entry and one `note`; the text has a line `memories (2):` followed by `  - <title>` for each live memory, after the hot view and before the readme body; the closed memory and the note are absent.
  - `the_memory_list_is_cut_at_20_with_the_find_line`: 23 memories → 20 titles and the line `  … 3 more: codescout box <key> find "<words>"`.
  - `a_box_with_no_memory_prints_no_memory_line`.
  - `the_json_open_view_has_the_memories`: `value["memories"]` is `[{"key":…,"title":…}, …]`, uncut.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib open::`. Expected: FAIL.
- [ ] **Step 3: Implement** `memory_rows` and the text and JSON output.
- [ ] **Step 4: Write the failing tests** in `write.rs`:
  - `add_of_kind_memory_to_a_box_without_the_kind_adds_it_to_the_readme_and_says_so`: a box with kinds `[note]`, statuses `open: open, done: terminal`; `add --kind memory --title T` exits 0; the readme now lists `memory` in `entry_kinds` and in `anchored_kinds` together with the kinds that held anchors before (`decision` stays when it is declared), and has the status `kept: deferred`; the answer has one line naming each readme change; the entry status is `kept` and `revisit_by` is today + 90 days.
  - `add_of_kind_memory_without_status_starts_in_the_first_deferred_status`: the laws-shaped box (`new: open`, `in-force: deferred`) with `memory` declared → status `in-force`, `revisit_by` today + 90.
  - `add_of_kind_memory_with_a_status_keeps_it`.
- [ ] **Step 5: Implement** in `file`: when `entry.kind == Some("memory")`, read the schema; when `memory` is not declared, change the readme frontmatter through the door, as `box new` writes a readme (`through_the_door`, `src/cli/boxes/new.rs`), and add the readme path to the commit of the add; then set the status and `revisit_by` when no `--status` was given.
- [ ] **Step 6: Run** both test sets: PASS.
- [ ] **Step 7: Commit**: `feat(box): the open view lists a box's memories, and add --kind memory sets up the kind`.

### Task 4: The `.hidden/` ignore line

**Files:**
- Create: `src/cli/boxes/files.rs` (add `mod files;` in `src/cli/boxes/mod.rs`)
- Modify: `src/cli/boxes/new.rs` (`make_box`, L837-893: after `through_the_door` succeeds)
- Modify: `.gitignore` of this repository (add `.hidden/`; this repository already has its boxes, so no `box new` adds it)
- Test: `files.rs` tests, `new.rs` tests

**Interfaces:**
- Produces: `pub(super) fn hidden_is_ignored(root: &Path, collection_dir: &str) -> bool` (true when `git check-ignore -q -- <collection_dir>/.hidden/probe` exits 0); `pub(super) fn ensure_hidden_ignored(root: &Path, collection_dir: &str) -> std::io::Result<bool>` (`Ok(true)` when it appended the line `.hidden/` to `<root>/.gitignore`, creating the file when absent, with a newline first when the file does not end in one; `Ok(false)` when git already ignores the folder).
- Produces: `make_box` pushes `.gitignore` into `also_commit` and the note `added the line .hidden/ to .gitignore: the local files of a box are never committed` when `ensure_hidden_ignored` returns `Ok(true)`; an `Err` is a note, never a refusal.

- [ ] **Step 1: Write the failing tests** in `files.rs`: `ensure_appends_the_line_once` (no `.gitignore` → created with `.hidden/\n`; a second call returns `Ok(false)` and leaves the bytes alone); `ensure_puts_the_line_on_its_own_line` (a file `target` with no final newline → `target\n.hidden/\n`); `ensure_asks_git_not_the_file` (a `.gitignore` with `*.pdf` only: `hidden_is_ignored` is false and ensure appends; a `.gitignore` with `**/.hidden` already: `Ok(false)`); `a_negated_hidden_folder_gets_the_line_after_it` (`!.hidden/` → the line is appended and `hidden_is_ignored` is then true).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib boxes::files`. Expected: FAIL.
- [ ] **Step 3: Implement** both functions.
- [ ] **Step 4: Write the failing test** in `new.rs`: `box_new_adds_the_hidden_line_and_names_gitignore_in_the_commit_line`: in a repo with no `.gitignore` line, `box new` answers with the note and its commit line names `.gitignore`; a second `box new` of another key does not name it.
- [ ] **Step 5: Implement** the call in `make_box`; run Steps 1 and 4 tests: PASS.
- [ ] **Step 6:** Add `.hidden/` to this repository's `.gitignore`. Check: `git check-ignore -v docs/trackers/ledgers/bugs/.hidden/x.pdf` prints the `.gitignore` line.
- [ ] **Step 7: Commit** `files.rs`, `mod.rs`, `new.rs`, `.gitignore`: `feat(box): the harness ignores the .hidden/ folders of every box`.

### Task 5: `add --attach <file> [--hidden]`

**Files:**
- Modify: `src/cli/boxes/files.rs`
- Modify: `src/cli/boxes/write.rs` (`AddArgs`, L180-190; `add_args`, L320-369; `add`, L686-720; `file`, L725-895)
- Modify: the card text of `add` (`codescout box help add`; find it with `grep -rn "file an entry" src/cli/boxes`)
- Test: `files.rs` and `write.rs` tests

**Interfaces:**
- Produces in `files.rs` (it uses `super::write::Refusal`, which is `pub(super)` in `write.rs`; `new.rs` has its own `Refusal`, which is a different type):
  - `pub(super) struct Attached { pub rel: String, pub hidden: bool, pub unchanged: bool }`
  - `pub(super) fn check_sources(root: &Path, sources: &[String]) -> Result<Vec<PathBuf>, Refusal>`: each source (relative to the current folder, or absolute) is a regular file that can be read; a missing path, a folder, or a link to a folder is refused naming it.
  - `pub(super) fn attach(root: &Path, collection_dir: &str, entry_key: &str, sources: &[PathBuf], hidden: bool) -> Result<Vec<Attached>, Refusal>`: copies each source to `<collection_dir>/<files|.hidden>/<entry_key>/<file name>`; a destination with the same bytes is `unchanged: true` and not rewritten; a destination with other bytes is refused before any copy of the call.
  - `pub(super) fn attach_lines(attached: &[Attached]) -> Vec<String>`: `attached: <rel> (committed)` or `(hidden)`, and `(unchanged)` for a no-op.
- Produces in `write.rs`: `AddArgs { attach: Vec<String>, hidden: bool, .. }`; `--attach <path>` repeats, `--hidden` is a switch; `--hidden` without `--attach` is a note (ignored).

- [ ] **Step 1: Write the failing tests** in `write.rs`:
  - `add_with_attach_copies_into_files_and_commits_it_with_the_entry`: a `commit: new-entries` box; `add --title T --attach a.pdf` → `files/<key>/a.pdf` exists, `git show --stat HEAD` names the entry and the file, the answer has `attached: …/files/<key>/a.pdf (committed)`.
  - `add_with_attach_hidden_copies_into_hidden_and_commits_only_the_entry`: the file is in `.hidden/<key>/`, HEAD names only the entry, and `.gitignore` has `.hidden/` (added by this call when absent, and HEAD then also names `.gitignore`).
  - `add_with_a_missing_attach_source_files_nothing`: exit 2, no entry file, no commit.
  - `add_with_attach_hidden_in_a_linked_worktree_is_refused_naming_the_main_checkout`: exit 2, nothing written (use `door::worktree_testkit`, as `promote_in_a_linked_worktree_writes_the_worktree_files` does).
  - `add_with_attach_in_a_batched_box_prints_the_git_line_for_the_file`: a `commit: batched` box; the entry is pending; the batched record names the entry only; stdout has a `git add -- <file> && git commit …` line for the attached file.
  - `add_with_attach_in_a_box_that_never_commits_names_the_file_in_its_line`.
  In `files.rs`: `attach_of_the_same_bytes_is_unchanged`, `attach_of_other_bytes_to_an_existing_name_is_refused_and_copies_nothing` (two sources, the second conflicts → neither is copied).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib add_with_attach attach_of`. Expected: FAIL.
- [ ] **Step 3: Implement.** In `add`, call `check_sources` and the worktree refusal (`crate::memory::intent::boxes::linked_worktree`) after parsing and before the lock. In `file`, after the entry is filed, call `ensure_hidden_ignored` when `hidden`, then `attach`; add the committed files (and `.gitignore` when it changed) to `created_rels` for `record_or_commit` in a `new-entries` box; in a batched box keep them out of the record and print the git line. An `attach` error after the entry is filed is exit 1 naming the entry (the card's "failed after writing; names the files").
- [ ] **Step 4: Run** the tests: PASS. Update the card text of `add` with `[--attach F [--hidden]]`; run the card tests (`scripts/with-slot.sh cargo test --lib card`).
- [ ] **Step 5: Commit**: `feat(box): add --attach copies a file into the entry's files/, or .hidden/ with --hidden`.

### Task 6: `edit <entry> --attach <file> [--hidden]`

**Files:**
- Modify: `src/cli/boxes/write/rewrite.rs` (`RewriteArgs`, L101-114; `rewrite_flags`, L121; `rewrite_args`, L315-370; `rewrite`, L420-511)
- Modify: the card text of `edit`
- Test: `rewrite.rs` tests

**Interfaces:**
- Consumes: `check_sources`, `attach`, `attach_lines`, `ensure_hidden_ignored` (Tasks 4-5).
- Produces: `RewriteArgs { attach: Vec<String>, hidden: bool, .. }`, read for `RewriteVerb::Edit` only; an edit with `--attach` and no other change is valid and calls no door function.

- [ ] **Step 1: Write the failing tests**: `edit_with_only_attach_copies_the_file_and_prints_a_line_naming_it` (exit 0; the entry file is unchanged; the printed git line names `files/<key>/a.pdf`); `edit_with_a_change_and_attach_does_both`; `edit_with_attach_hidden_names_no_file_in_the_line`; `edit_with_attach_hidden_in_a_linked_worktree_is_refused_naming_the_main_checkout`; `now_and_close_ignore_attach_with_a_note`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib edit_with`. Expected: FAIL.
- [ ] **Step 3: Implement**; pass the committed paths into the path list of `changed(...)`.
- [ ] **Step 4: Run**: PASS. Update the card text of `edit`.
- [ ] **Step 5: Commit**: `feat(box): edit --attach adds files to an entry`.

### Task 7: `show` lists the files of an entry

**Files:**
- Modify: `src/cli/boxes/files.rs`, `src/cli/boxes/read.rs` (`show`, L520-651)
- Test: `read.rs` tests

**Interfaces:**
- Produces: `pub(super) struct EntryFile { pub rel: String, pub bytes: u64, pub hidden: bool }`; `pub(super) fn entry_files(root: &Path, collection_dir: &str, entry_key: &str) -> Vec<EntryFile>` (both folders, recursive, sorted by `rel`).

- [ ] **Step 1: Write the failing tests**: `show_lists_the_files_of_the_entry_with_size_and_state` (text: a line `files:` then `  - files/<key>/a.pdf (12 B, committed)` and `  - .hidden/<key>/b.pdf (3 B, hidden)`, paths relative to the box folder); `show_of_an_entry_with_no_file_prints_no_files_line`; JSON: `value["files"]` is `[{"path":…, "bytes":…, "state":"committed"|"hidden"}]`.
- [ ] **Step 2: Run**, FAIL. **Step 3: Implement.** **Step 4: Run**, PASS.
- [ ] **Step 5: Commit**: `feat(box): show lists an entry's files`.

### Task 8: `check` reports the files of a box

**Files:**
- Modify: `src/cli/boxes/files.rs`, `src/cli/boxes/check.rs` (`Findings`, L56-109, `is_empty`, L111-124, `findings`, L198-268, and the text and JSON report of the findings)
- Test: `check.rs` tests

**Interfaces:**
- Produces: `pub(super) struct FileReport { pub findings: Vec<String>, pub notes: Vec<String> }`; `pub(super) fn file_report(root: &Path, loaded: &LoadedCollection) -> FileReport`.
- Produces: `Findings { files: Vec<String>, .. }`, counted by `is_empty`; the notes join `Findings::notes`.

The rules, each one a line:
- Finding: `<collection_dir>/files/<name>/: no entry of this box has the key <name>`.
- Finding: `<entry path>: links files/<…>, which does not exist`, for a live entry (status class not `Terminal`). A link is any `files/<entry-key>/…` or `.hidden/<entry-key>/…` text in the body that names a path below the box folder.
- Note: `<entry path>: links .hidden/<…>, which is not on this machine`.
- Finding: `.hidden/ of this box is not ignored by git; add the line .hidden/ to .gitignore` (from `hidden_is_ignored`).
- Note: `<collection_dir>/files/<…>: <n> MB, committed; attach it with --hidden to keep it out of git`, for a file over 5 MB.
- No line for a file directly in `.hidden/`, or in `.hidden/<name>/` with no entry.

- [ ] **Step 1: Write the failing tests**, one per rule, named after the rule (for example `check_reports_a_files_folder_with_no_entry`, `check_notes_a_missing_hidden_link_as_not_on_this_machine`, `check_skips_the_links_of_a_closed_entry`, `check_says_nothing_about_loose_hidden_files`), and `check_of_a_box_with_entry_files_is_clean` (exit 0).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib check_`. Expected: FAIL.
- [ ] **Step 3: Implement.** **Step 4: Run**, PASS.
- [ ] **Step 5: Commit**: `feat(box): check reports orphan file folders, broken file links and an unignored .hidden/`.

### Task 9: `promote` moves the files with the entry

**Files:**
- Modify: `src/cli/boxes/files.rs`, `src/cli/boxes/promote.rs` (`steps`, L455-534; `Done`; the answer and its commit line)
- Test: `promote.rs` tests

**Interfaces:**
- Produces: `pub(super) fn move_entry_files(root: &Path, from_dir: &str, old_key: &str, to_dir: &str, new_key: &str) -> std::io::Result<Vec<(String, String)>>` (moves both folders when present; returns `(old rel, new rel)` per file); `pub(super) fn rewrite_file_links(body: &str, old_key: &str, new_key: &str) -> String` (replaces only the exact prefixes `files/<old_key>/` and `.hidden/<old_key>/`).
- Produces: `Done { moved: Vec<(String, String)>, .. }`.

- [ ] **Step 1: Write the failing tests**: in `files.rs`, `rewrite_file_links_changes_only_the_exact_prefix` (`files/k/a.pdf` → `files/n/a.pdf`; `files/k-2/a.pdf` and `files/kk/a.pdf` unchanged; `.hidden/k/b` → `.hidden/n/b`). In `promote.rs`: `promote_moves_the_files_and_rewrites_the_links_of_the_new_entry` (the files are under the target box with the new key, the new body links them, the commit line names the moved committed files at both paths, the answer has one line per moved folder); `promote_keeps_the_state_of_each_file` (a `.hidden` file stays in `.hidden/`); `promote_to_file_leaves_the_files_and_says_so`. In `end.rs`: `end_moves_the_files_with_the_stream` (a stream whose entries are all terminal, with `files/<k>/a.py` and `.hidden/<k>/b.pdf`: `end` succeeds, both files are below `docs/trackers/streams/archive/<key>/`, and the commit lines of `end` name `a.py` at its new path and never `b.pdf`). `end` needs no code change: after Task 1 the entry files give `readiness` (`src/cli/boxes/end.rs:129`) no tree problem; this test proves it.
- [ ] **Step 2: Run**, FAIL.
- [ ] **Step 3: Implement.** After the target is filed (its key is known only then), move the folders and rewrite the links of the new entry through the door (`box_edit` or the door's update of the body); then close the source as today.
- [ ] **Step 4: Run**, PASS.
- [ ] **Step 5: Commit**: `feat(box): promote moves an entry's files and rewrites their links`.

### Task 10: The harness text, then the gate

**Files:**
- Modify: `.codescout/harness.md` (a short section `## The files of an entry`: the two folders, the flags, the `.hidden/` line, and that a script there runs with `codescout py <path>`)
- Modify: `docs/trackers/ledgers/horizon/2026-11-24-a-box-carries-helper-scripts-that-are-not-verbs-a-readme.md` and the friction `2026-11-24-a-collection-readme-needs-a-property-for-raw-files-of-any` through `codescout box <key> now`, naming the merge commit; close both as done after the merge (`codescout box <key> close <entry> <status>`; read each readme for the terminal status).

- [ ] **Step 1:** Write the harness section (5 lines at most; the readme-body budget of `check` is 2,000 bytes for box readmes, and the harness index is read at every root view).
- [ ] **Step 2:** Run `./scripts/gate.sh` in the background (`run_command(..., run_in_background=true)`) and wait for the wake. Expected: every lane passes.
- [ ] **Step 3:** Commit the harness text; update and close the two entries; commit their lines.
