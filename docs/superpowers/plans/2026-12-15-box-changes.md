# `codescout box changes` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A session runs `codescout box changes` and sees which box entries were added, edited, moved to another status or removed since it last ran `changes`: entries only, no bodies.

**Architecture:** A new module `src/cli/boxes/changes.rs` holds the pure diff, the reader of the boxes and the per-session state file `.codescout/box/seen/<session>.json`. `changes` is a reserved root key beside `flush` and `mv`, not a core verb, so the core stays at fifteen verbs. The first `codescout box` call of a session writes the baseline in `run()`; only `changes` moves it.

**Tech Stack:** Rust, `serde_json`, `sha2`, `chrono`, `util::fs::atomic_write`; the lifecycle loaders of `src/librarian/lifecycle`.

**Spec:** `docs/boxes/knowledge/horizon/2026-12-15-codescout-box-changes-a-session-sees-which-entries-of-the.md` (the operator approved approach A and the design on 2026-12-15).

## Global Constraints

- Output carries the entry key, kind, status and title only, never a body. Each line is clipped with `read::clipped`.
- The core stays at fifteen verbs: `changes` is not added to `core::CORE`, so `harness.md` and the `fifteen` tests do not change.
- Only `changes` moves the baseline, and then for every collection it read (an unread entry and a collection that did not load keep their old rows). No other verb moves it.
- A box read compares the working tree, not `HEAD`.
- A negative answer names the scope it examined: the number of collections and entries and the time of the baseline (`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`).
- Write all text in English. A prompt surface that names the verb states the present only (`src/prompts/README.md`).

## Review Focus

- No session id (no `CLAUDE_CODE_SESSION_ID`, or a Codex root): `changes` refuses in one line; it does not print every entry as new. Owned by Task 4.
- An unreadable or corrupt state file: it counts as no baseline, is rewritten, and the answer says the baseline restarted. Owned by Task 3.
- A collection that is new since the baseline (a `box mv`, a new box): one line `+ collection <address> (N entries)`, not N entry lines. Owned by Task 1.
- An entry file that cannot be read or parsed: the collection stays in the answer, and the scope line counts the unread entries. Owned by Task 2.
- A box or collection named `changes`: `codescout box check` reports it as a reserved word, as it does for `timeline`. Owned by Task 4.

---

### Task 1: The pure diff

**Files:**
- Create: `src/cli/boxes/changes.rs`
- Modify: `src/cli/boxes/mod.rs` (add `mod changes;` beside `mod batch;`)

**Interfaces:**
- Produces, all in `changes.rs`:
  - `pub(super) struct Seen { pub status: String, pub hash: String }` (`Serialize`, `Deserialize`, `Clone`, `PartialEq`, `Debug`)
  - `pub(super) type Snapshot = BTreeMap<String, BTreeMap<String, Seen>>`: collection address → entry key → `Seen`
  - `pub(super) struct Line { pub key: String, pub kind: String, pub title: String, pub status: String }`
  - `pub(super) enum Change { Added(Line), Edited(Line), Moved { line: Line, from: String }, Gone(String) }`
  - `pub(super) struct CollectionChange { pub address: String, pub new_collection: Option<usize>, pub changes: Vec<Change> }`: `new_collection` is `Some(entry count)` when the collection is absent from the baseline, and `changes` is then empty
  - `pub(super) fn diff(old: &Snapshot, now: &Snapshot, lines: &BTreeMap<(String, String), Line>) -> Vec<CollectionChange>`: `lines` maps (address, key) of the current entries to what is printed; only collections with a change are returned, sorted by address

- [ ] **Step 1: Write the failing tests** in `changes.rs` `#[cfg(test)] mod tests`, one per rule:
  - `an_entry_only_now_is_added`
  - `an_entry_only_in_the_baseline_is_gone`
  - `a_changed_status_is_moved_and_names_the_old_status`
  - `a_changed_hash_with_the_same_status_is_edited`
  - `a_changed_status_and_hash_is_moved_not_edited`
  - `a_collection_absent_from_the_baseline_is_one_line_with_its_entry_count`
  - `a_collection_absent_now_is_not_reported` (a vanished collection is a `box mv`; its entries show in the new address)
  - `equal_snapshots_give_no_change`
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test -p codescout changes::tests` — Expected: FAIL (compile error, `diff` undefined).
- [ ] **Step 3: Implement** `diff` as map comparison per collection; a status change wins over a hash change.
- [ ] **Step 4: Run** the same command — Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): the pure diff of the changes verb` (add `changes.rs`, `mod.rs`).

### Task 2: Read the boxes into a snapshot

**Files:**
- Modify: `src/cli/boxes/changes.rs`
- Test: same file, using the `Repo` fixture of `src/cli/boxes/mod.rs` tests (`Repo::new()`, `repo.write(rel, text)`)

**Interfaces:**
- Consumes: `box_folder::collection_addresses(root) -> Vec<Address>` (`Address` prints `box/collection`), `collection::load_collection_lenient(root, target: &str) -> Result<LoadedCollection, _>`, `listing::rows(&LoadedCollection) -> Vec<Row>` with `Row { node: &EntryNode, live }`, `EntryNode { rel_path, key, meta: EntryMeta { entry_kind, title, status, .. } }`.
- Produces: `pub(super) struct Reading { pub snapshot: Snapshot, pub lines: BTreeMap<(String, String), Line>, pub entries: usize, pub unread: usize }` and `pub(super) fn read_boxes(root: &Path) -> Reading`.

- [ ] **Step 1: Write the failing tests:**
  - `read_boxes_holds_every_entry_live_and_terminal` (a repo with one collection, one open and one closed entry: both are in `snapshot`)
  - `the_hash_covers_title_and_body_but_not_the_frontmatter_status` (change only `status` and `status_since` in the file: same hash; change one body word: new hash; change the title: new hash)
  - `an_unreadable_entry_is_counted_not_fatal` (an entry file that cannot be read is counted in `unread` and the other entries are read)
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test -p codescout changes::tests::read_boxes` — Expected: FAIL.
- [ ] **Step 3: Implement** `read_boxes`: for each address load leniently, take `rows`, and hash with sha256 (`sha2`) of `title`, a NUL byte and the text after the frontmatter, read from `root.join(rel_path)`; keep the first 16 hex characters. Split the frontmatter with `crate::markdown::frontmatter` (as `scratch.rs` does). A collection that does not load is skipped and its `unread` is not counted.
- [ ] **Step 4: Run** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): read every box into a snapshot for changes`.

### Task 3: The per-session state file

**Files:**
- Modify: `src/cli/boxes/changes.rs`, `src/cli/boxes/batch.rs` (move the validity check of `session_file_name` into `pub(super) fn valid_session_name(session: &str) -> Result<()>`; `session_file_name` calls it, so one rule names a usable session)

**Interfaces:**
- Produces: `pub(super) struct Stored { pub taken: String, pub collections: Snapshot }` (`taken` is RFC 3339 UTC); `pub(super) fn seen_path(root: &Path, session: &str) -> Result<PathBuf>` (`<root>/.codescout/box/seen/<session>.json`); `pub(super) fn load(root: &Path, session: &str) -> Option<Stored>` (`None` when the file is absent or cannot be parsed); `pub(super) fn store(root: &Path, session: &str, stored: &Stored) -> Result<()>` (atomic, creates the folder, then removes files of that folder older than 14 days).

- [ ] **Step 1: Write the failing tests:** `store_then_load_round_trips`; `a_corrupt_file_loads_as_none`; `a_session_name_with_a_slash_is_refused`; `store_removes_files_older_than_14_days_and_keeps_newer_ones` (set mtimes with `filetime` if the crate has it, else with `File::set_modified`).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test -p codescout changes::tests::store` — Expected: FAIL.
- [ ] **Step 3: Implement** with `util::fs::atomic_write(path, &json)`.
- [ ] **Step 4: Run** the new tests and `batch::tests` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): the per-session baseline file of changes`.

### Task 4: The verb, the first-call baseline and the answer

**Files:**
- Modify: `src/cli/boxes/changes.rs`; `src/cli/boxes/mod.rs` (`show()` arm `(Some("changes"), _)` beside `decisions`; `is_root_command`; the `usage_input` arms; the call of `changes::ensure_baseline` in `run()` after `skeleton::ensure`); `src/cli/boxes/new.rs` (`RESERVED_KEYS`, sorted); `src/cli/boxes/core.rs` (`ROOT_HELP` line); `src/cli/boxes/check.rs` (the reserved-word test list)

**Interfaces:**
- Consumes: Tasks 1 to 3; `Session { id: Option<String>, .. }` and `Session::codex_root(id)` from `core.rs`; `read::clipped`.
- Produces: `pub(super) fn ensure_baseline(args: &BoxArgs, root: &Path, session: &Session)` (writes the baseline when the session has a usable id and no file; silent; never fails the call); `pub(super) fn run(root: &Path, args: &[String], json: bool, session: &Session) -> Result<Outcome>`.

**The answer:**

```
changes since 2026-12-15T06:12:03Z (48 collections, 1140 entries)
quality/bugs
  + 2026-12-15-foo-bar  bug  open  <title>
  ~ 2026-12-14-baz  bug  open  <title>        edited
  > 2026-12-13-qux  bug  fixed  <title>       was open
  - 2026-12-12-old                            gone
runtime/inbox  + collection (4 entries)
```

With no change: `no changes since 2026-12-15T06:12:03Z (48 collections, 1140 entries; 0 unread)`. No session id: `NOT DONE — no session id: changes compares with what this session last saw, and this call has none`. With `--json`: one object `{"since", "collections", "entries", "unread", "changed": [{"address", "new_collection", "changes": [...]}]}`. `changes --since YYYY-MM-DD` is stateless: it lists the entries whose `created` or `status_since` is on or after the date, in the same lines, and it moves no baseline; it cannot see a body edit, and its answer says so in one line.

- [ ] **Step 1: Write the failing tests** in `mod.rs` tests with the `Repo` fixture and a `Session` with an id:
  - `the_first_box_call_writes_the_baseline_and_changes_then_shows_nothing`
  - `changes_shows_an_added_edited_moved_and_gone_entry_once_and_the_next_call_shows_nothing`
  - `changes_moves_the_baseline_only_for_the_collections_it_printed` (an entry added while `changes` ran with `--since` stays unseen)
  - `a_call_without_a_session_id_refuses_in_one_line`
  - `a_corrupt_state_file_restarts_the_baseline_and_says_so`
  - `a_key_less_changes_does_not_read_a_box_named_changes_as_a_box` (the reserved key wins; `check` reports the box)
  - `the_deciders_of_one_call_agree_on_help_and_json_for_every_typed_form` gets rows for `changes`, `changes --help` and `changes --json`
  - `an_empty_answer_names_its_scope`
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test -p codescout boxes::tests::changes` — Expected: FAIL.
- [ ] **Step 3: Implement** `ensure_baseline` and `run`. `run` reads the boxes, diffs with the stored baseline, prints, then stores the new snapshot as the baseline, with carry-overs: an entry that could not be read keeps its old row, and a collection that did not load keeps its whole old baseline, so neither is gone or changed. `--since` stores nothing.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test -p codescout boxes::` — Expected: PASS, with no change in the count tests of `core.rs`.
- [ ] **Step 5: Commit** `feat(box): codescout box changes`.

### Task 5: Surfaces, measurement and the gate

**Files:**
- Modify: `.codescout/system-prompt.md` and the `src/prompts/` files that list `box flush` or `box timeline` beside the root verbs (grep for `box flush`; add `changes` there, one line, present tense); `src/main.rs` doc comment of `Box` only if it lists the root commands.

- [ ] **Step 1:** Run `grep -rn "box flush" src/prompts .codescout docs/conventions` and add one line for `changes` where `flush` is listed with the root commands.
- [ ] **Step 2:** Measure on this checkout and write the numbers in the horizon entry: the size of one state file and the time of the first `codescout box` call before and after the change (`time codescout box help`, ten runs each).
- [ ] **Step 3:** Run `./scripts/gate.sh` in the worktree — Expected: PASS.
- [ ] **Step 4:** Set the horizon entry `adopted` with `**Promoted to:**` naming this plan: `codescout box knowledge/horizon edit <entry> --status adopted`, then commit the entry.
- [ ] **Step 5: Commit** `docs(box): changes in the root help and the prompt surfaces`.
