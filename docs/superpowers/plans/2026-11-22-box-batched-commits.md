---
id: a0b4047acb80a31c
kind: plan
status: draft
title: 'Batched box commits: implementation plan'
---

# Batched box commits Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a box whose readme says `commit: batched` records each write and commits all of a session's writes in one commit at the end of its turn.

**Architecture:** the write verbs append a record (path, pre-image blob, post-image blob, session, pid) to `.codescout/state/batched/<session>.jsonl` under the CLI write lock. `codescout box flush` builds one chain per path, judges each chain against `HEAD` and the working tree, and commits the eligible ones in one private-index commit that stages the recorded blobs by id. A companion `Stop` hook runs flush; any `codescout box` call flushes the records of dead sessions and shows pending and stuck paths.

**Tech Stack:** Rust (`src/cli/boxes/`, `src/librarian/lifecycle/schema.rs`), `git` plumbing as processes (as `commit.rs` does today), Node for the companion hook (`../claude-plugins/codescout-companion/hooks/`).

**Spec:** `docs/superpowers/specs/2026-11-22-box-batched-commits-design.md` (`a89fcf92b`). Read it first; this plan argues from it and does not repeat its reasons.

## Precondition

Box core part 2 (`docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`, branch `feat/box-core-part-2-20261121`, session `913e8652`) is on `experiments`: core `add`, `now`, `edit`, `close` in `src/cli/boxes/write.rs`, `codescout.box.add|now|edit|close`, and `crate::memory::intent::boxes::linked_worktree`. Branch this plan's worktree from `experiments` after that landing. Before Task 5, read the landed `write.rs` (`add`, `file`, `now`, `edit`, `close`) and record any signature that differs from this plan in the SDD ledger.

## Global Constraints

- `commit_with`'s guarantees stay for `commit: new-entries`: a private index from a base read once, the nonce lookup, the undo on a moved `HEAD`, the shared-index sync, no `git add` in the shared index.
- The write lock covers the record append and the whole flush, so two flushes cannot commit one chain twice. Take it with `crate::cli::write_lock::take_at(root, timeout, "box flush")` (or `take` where a `ToolContext` exists).
- Batching needs `CLAUDE_CODE_SESSION_ID`. With no session id, `batched` behaves as `new-entries`: `add` commits at once and `now`, `edit`, `close` print the commit line.
- `git config codescout.boxCommit false` vetoes both values: a batched box then records nothing and prints the commit line.
- The pending line, verbatim: `pending: committed at the end of the turn (codescout box flush)`.
- The flush commit subject: `docs(trackers): box flush: <n> entries in <boxes>` (`<boxes>` comma-separated, sorted); the body lists each path with its box and verb.
- Trailers: `Session-Id` of the flushing session; one `Co-Authored-Session-Id` per other session of an included chain.
- The `Stop` hook never blocks the stop and stays under about 2 s; it logs failures to `codescout-companion.log` and returns `continue: true`.
- `flush` is a reserved key. `flush` is not a session's first box call (no card, no first-call row).
- Linked worktree: targeted tests per commit (`scripts/with-slot.sh cargo test <filter>`), the gate once at integration on the branch rebased onto `experiments`. Nothing is pushed.
- `CLAUDE.md` gains no line unless its byte budget allows; the exception to "commit at once" lives in `.codescout/harness.md` and `docs/conventions/shared-checkout-commit-sequence.md`.

## Review Focus

1. **A torn last record line** (a crash mid-append): the reader skips it, names the file and line in the flush output, and flushes the rest. Test in Task 2.
2. **Two flushes at once** (the `Stop` hook and another session's dead sweep): the second waits on the lock and finds nothing left to commit. Test in Task 4.
3. **An existing entry deleted by hand** (`rm`) before flush: the working blob is absent, `HEAD` holds the entry and the chain's last `post` is not absent, so the chain is stuck and shown with how to restore the file; nothing is committed for it. A pending NEW entry deleted by hand (`HEAD` lacks it, the working file is gone) is done by rule 7 of the spec: its records are dropped and nothing is committed (ruling 2026-11-22: `judge` returns `Done` first when the working blob equals the `HEAD` blob). Test in Task 2 (judge) and Task 6 (view).
4. **Hundreds of pending records**: one commit; the body lists every path. Test in Task 4 with 300 records.
5. **A chain whose records sit in two session files** (two live sessions edit one entry): one flush commits it with a `Co-Authored-Session-Id` and removes the records from both files. Test in Task 4.

---

### Task 1: `CommitMode` in the schema

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`CollectionSchema`, `parse_commit`, the tests near lines 572-590)
- Modify: `src/cli/boxes/commit.rs` (`commit_with`, line 192)
- Modify: `src/librarian/lifecycle/collection/tests.rs` (line 787)

**Interfaces:**
- Produces: `pub enum CommitMode { Never, NewEntries, Batched }` (`Debug, Clone, Copy, PartialEq, Eq, Default` with `Never` the default); `CollectionSchema.commit: CommitMode` replaces `commit_new_entries: bool`.

- [ ] **Step 1: Write the failing tests** in `schema.rs`: `commit_batched_is_read` (`commit: batched` gives `CommitMode::Batched`); `commit_takes_only_new_entries_or_batched` (the existing bad-value list plus `Batched`, `batch`; the error text contains both `new-entries` and `batched`); rename the existing `commit_new_entries_is_read` assertion to `s.commit == CommitMode::NewEntries`; in `commit.rs` tests, `it_does_not_commit_a_batched_box` (reason contains `batched`, state unchanged).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle::schema cli::boxes::commit` — FAIL.
- [ ] **Step 3: Implement.** `parse_commit` returns `CommitMode`; the malformed text is `must be \`new-entries\` or \`batched\`, or absent`. `commit_with` returns `NotCommitted` with reason `the box's readme says commit: batched; codescout box flush commits it` when the mode is `Batched`, and keeps today's reason for `Never`.
- [ ] **Step 4: Run** the same command — PASS.
- [ ] **Step 5: Commit** `feat(box): the readme key commit takes batched as a second value`.

### Task 2: Records, chains and the judge (`batch.rs`)

**Files:**
- Create: `src/cli/boxes/batch.rs`; add `mod batch;` in `src/cli/boxes/mod.rs`
- Test: unit tests in `batch.rs`

**Interfaces:**
- Produces:
  - `pub const BATCH_DIR: &str = ".codescout/state/batched";`
  - `pub enum Blob { Absent, Id(String) }`, serialised as the string `"absent"` or the hex id.
  - `pub struct BatchRecord { #[serde(rename = "box")] pub box_key: String, pub path: String, pub verb: String, pub pre: Blob, pub post: Blob, pub session: String, pub pid: Option<i64>, pub at: String }`.
  - `pub fn blob_of(root: &Path, rel: &str) -> Result<Blob>`: `git hash-object -w -- <rel>` (absent file gives `Blob::Absent`; a symbolic link or a non-file is an error).
  - `pub fn head_blob(root: &Path, base: &str, rel: &str) -> Result<Blob>`: `git rev-parse --verify --quiet <base>:./<rel>`, after checking that `<base>` resolves to a commit (a bad base or a repository with no commit is an error, a missing path is `Absent`); both blob functions refuse an absolute path and a `..` component.
  - `pub fn record_write(root: &Path, rec: &BatchRecord) -> Result<()>`: append one JSON line to `<root>/BATCH_DIR/<session>.jsonl`; create the folder with a `.gitignore` of `*` on first use (as `run_verb::make_state_dir` does). The caller holds the write lock. The `at` of a record is `record_time(now)`; `record_write` refuses any other shape.
  - `pub fn record_time(now: SystemTime) -> String`: fixed width UTC with microseconds and a trailing `Z` (27 characters). Records of one chain are ordered by comparing `at` as text.
  - `pub struct RecordSet { pub by_session: BTreeMap<String, Vec<BatchRecord>>, pub torn: Vec<(String, usize)> }`; `pub fn read_records(root: &Path) -> Result<RecordSet>` (a line that does not parse is listed in `torn` by file name and 1-based line, and skipped).
  - `pub struct Chain { pub path: String, pub records: Vec<BatchRecord> }`; `pub fn chains(set: &RecordSet) -> Vec<Chain>` (one chain per path, records ordered by `at`, ties kept in file order).
  - `pub enum Verdict { Eligible, Done, Stuck(String) }`; `pub fn judge(chain: &Chain, head: &Blob, work: &Blob, held: &dyn Fn(&str) -> bool) -> Verdict`.
  - `pub fn remove_paths(root: &Path, paths: &BTreeSet<String>) -> Result<()>`: rewrite each session file without the records of `paths` (`crate::util::fs::atomic_write`), delete a file left empty.
- A move (an archive move by `close`) is written as two records: the old path with `post: Absent`, the new path with `pre: Absent` (plan call; the spec leaves it to the builder).

- [ ] **Step 1: Write the failing tests** for `judge`, one per rule of spec D3 step 3 and rules 7 and 8:
  - `a_new_entry_untouched_since_its_record_is_eligible` (head `Absent`, work = post).
  - `add_now_close_chain_is_eligible_with_the_last_post`.
  - `a_working_blob_equal_to_head_is_done` (someone committed by hand).
  - `an_unrecorded_edit_is_stuck_and_says_the_working_file_changed`.
  - `a_peer_commit_of_another_blob_is_stuck_and_says_head_changed`.
  - `a_gap_in_the_chain_is_stuck` (a record's `pre` differs from the previous `post`).
  - `a_held_session_in_the_chain_is_stuck_and_names_it`.
  - `an_existing_entry_deleted_by_hand_is_stuck` (head and first pre `v1`, last post `v2`, work `Absent`; Review Focus 3) and `a_pending_new_entry_deleted_by_hand_is_done` (head, first pre and work `Absent`, last post an id).
  - Records: `record_write_creates_the_folder_and_its_gitignore`; `a_torn_last_line_is_listed_and_skipped` (Review Focus 1); `chains_merge_records_of_two_sessions_by_time`; `remove_paths_deletes_an_emptied_file_and_keeps_other_records`; `blob_of_writes_the_object` (`git cat-file -e <id>` succeeds after the call).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::batch` — FAIL.
- [ ] **Step 3: Implement** `batch.rs`. `judge` checks, in this order, and the `Stuck` text names the first failed condition: held session; links between records; `head == first pre` (else, if `work == head`, `Done`); `work == last post`.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(box): batch records, chains and the judge of a chain`.

### Task 3: `commit_blobs` in `commit.rs`

**Files:**
- Modify: `src/cli/boxes/commit.rs`
- Test: unit tests in `commit.rs` (reuse its `repo`/`Git { before }` test helpers)

**Interfaces:**
- Consumes: `Blob` (Task 2).
- Produces: `pub struct StagedBlob { pub path: String, pub blob: Blob }`; `pub(super) fn commit_blobs(git: &Git, staged: &[StagedBlob], subject: &str, body: &str, co_authors: &[String]) -> Result<CommitOutcome>`.

- [ ] **Step 1: Write the failing tests:**
  - `commit_blobs_commits_the_recorded_blob_not_the_file_on_disk`: stage blob A, overwrite the file with B before the commit (through `Git.before`), assert `git show HEAD:<path>` is A.
  - `commit_blobs_removes_a_path_and_syncs_the_removal_into_the_shared_index`: after the commit, `git diff --cached --name-only` is empty and `git ls-files <path>` is empty.
  - `commit_blobs_undoes_a_commit_built_on_a_moved_head` (as `commit_with`'s test).
  - `commit_blobs_writes_one_co_authored_trailer_per_co_author`.
  - `commit_blobs_finds_its_own_commit_by_the_nonce_under_a_peer_commit_with_the_same_subject`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::commit` — FAIL.
- [ ] **Step 3: Implement.** Share the base resolution, the nonce lookup and the undo with `commit_with` by extracting private helpers; do not change `commit_with`'s outcomes. Stage with `update-index --add --cacheinfo 100644,<id>,<path>` and `update-index --remove -- <path>` in the private index; sync the shared index with the same two forms (`--force-remove` for a removal), with the retries `sync_shared_index` uses.
- [ ] **Step 4: Run** — PASS, and the existing `commit_with` tests still pass.
- [ ] **Step 5: Commit** `feat(box): commit_blobs stages recorded blobs by id and syncs removals`.

### Task 4: `codescout box flush`

**Files:**
- Create: `src/cli/boxes/flush.rs`
- Modify: `src/cli/boxes/mod.rs` (`show`, the async run path, `is_root_command`), `src/cli/boxes/core.rs` (`RESERVED_KEYS`, `ROOT_HELP`, `first_box_call` exemption, the reserved-keys test), `src/main.rs` (the `box` command text)
- Test: unit tests in `flush.rs`; `tests/cli_box.rs`

**Interfaces:**
- Consumes: Tasks 2 and 3; `SessionRegistry::load`, `SessionRegistry::resolve`, `RealProcProbe`, `ClaimLiveness::Live { pid, .. }`.
- Produces:
  - `pub enum Flusher { Session { id: String, pid: Option<i64> }, DeadSweep }`.
  - `pub struct FlushReport { pub sha: Option<String>, pub committed: Vec<String>, pub done: Vec<String>, pub stuck: Vec<(String, String)>, pub torn: Vec<(String, usize)> }`.
  - `pub fn flush(root: &Path, who: &Flusher, liveness: &dyn Fn(&str) -> Liveness, held: &dyn Fn(&str) -> bool, now: SystemTime) -> Result<FlushReport>`, where `pub enum Liveness { Live { pid: i64 }, Dead, Unknown }` (`Unknown` = `UnresolvableHere`).
  - CLI: `codescout box flush [--session <id>] [--json]`. Without `--session`, the id is `CLAUDE_CODE_SESSION_ID`; with neither, `NOT DONE — flush needs a session id; …`.
- Which chains a flush takes (spec D3 step 2, D5): `Session` takes every chain with a record whose `session` is the flusher's id or whose `pid` equals the flusher's pid; `DeadSweep` takes the chains of sessions whose liveness is `Dead` or `Unknown` and whose record file's mtime is older than one hour. A chain is taken whole, whatever sessions it holds.
- `held(sid)`: `git show-ref --exists refs/holds/<sid>`; a lookup error counts as held.
- Exit codes: 0 when flush ran (stuck paths are printed, not an error); 1 when the commit step failed; 2 for a refusal. Under the write lock for the whole run; refused in a linked worktree with the core's worktree text.

- [ ] **Step 1: Write the failing tests:**
  - Unit: `flush_of_a_session_commits_its_chains_in_one_commit_and_removes_the_records`; `entries_of_two_batched_boxes_in_one_turn_make_one_commit_whose_subject_names_both`; `head_moving_during_flush_undoes_the_commit_and_keeps_every_record`; `flush_takes_records_of_another_id_with_the_same_pid` (the `/clear` case); `dead_sweep_skips_a_record_file_younger_than_an_hour`; `dead_sweep_counts_unknown_as_dead_after_an_hour`; `a_chain_held_in_two_session_files_is_committed_once_with_a_co_author_and_leaves_neither_file` (Review Focus 5); `three_hundred_records_make_one_commit_whose_body_lists_every_path` (Review Focus 4); `a_done_chain_loses_its_records_and_makes_no_commit`; `a_stuck_chain_keeps_its_records_and_is_reported`.
  - `tests/cli_box.rs` (real binary, scratch repository, `commit: batched` readme): `box_flush_commits_pending_entries_once`; `two_flushes_at_once_commit_once` (Review Focus 2: start two `box flush` processes; one commit, the other reports nothing to commit); `box_flush_without_a_session_id_is_not_done`; `flush_is_a_reserved_key`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::flush` and `scripts/with-slot.sh cargo test --test cli_box flush` — FAIL.
- [ ] **Step 3: Implement** `flush.rs` and the dispatch: `flush` joins `help` and `new` as a root command; `RESERVED_KEYS` becomes `["flush", "help", "new", "scratch"]` (sorted); one `ROOT_HELP` line for it; the `CARD` 800-byte test stays green.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(box): codescout box flush commits the eligible chains of a session in one commit`.

### Task 5: The write paths record under `batched`

**Files:**
- Modify: `src/cli/boxes/write.rs` (part 2's `add`/`file`, `now`, `edit`, `close`), `src/cli/boxes/run_verb.rs` (`run_and_commit_to`)
- Test: unit tests in `write.rs` and `run_verb.rs`; `tests/cli_box.rs`

**Interfaces:**
- Consumes: `CommitMode` (Task 1), `blob_of`, `head_blob`, `record_write`, `BatchRecord` (Task 2), `linked_worktree` (part 2).
- Produces: `pub(super) fn record_or_commit(...)`, one function both routes call, that decides from `(schema.commit, session id, boxCommit veto)` among: commit now (`new-entries`, or `batched` with no session id, for a new entry), print the commit line, or record and print the pending line.

- [ ] **Step 1: Write the failing tests:**
  - `a_batched_add_writes_records_and_makes_no_commit` (one record: `pre: absent`, `post` = the file's blob, `verb: add`; `git log` unchanged; stdout ends with the pending line).
  - `now_and_close_of_a_batched_entry_record_pre_and_post` (two more records whose `pre` links to the previous `post`).
  - `close_into_archive_records_the_old_path_removed_and_the_new_path_created`.
  - `a_batched_box_without_a_session_id_commits_add_at_once_and_prints_the_line_for_now`.
  - `the_box_commit_veto_records_nothing_and_prints_the_commit_line`.
  - `run_and_commit_records_the_files_a_script_verb_created_in_a_batched_box` (stub verb from `run_verb.rs` tests; no commit; one record per created file).
  - `a_script_verb_of_a_batched_box_is_refused_in_a_linked_worktree`.
  - `tests/cli_box.rs`: `frictions_note_style_verb_records_and_flush_commits` (a stub script verb calling `codescout.doc.create`, then `box flush`).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::write cli::boxes::run_verb` — FAIL.
- [ ] **Step 3: Implement.** Take the pre-image blob before the door writes (`head_blob` is not the pre-image: use `blob_of` on the working file, or `Absent`), the post-image after, and record under the write lock the verb already holds. The pid comes from `SessionRegistry::resolve` on the session id (`Live { pid }`), else `None`. A script verb records only paths that `commit::refusal` accepts, exactly the set `commit_new_entries` would commit today.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(box): a batched box records its writes instead of committing them`.

### Task 6: The views show pending and stuck paths, and sweep dead sessions

**Files:**
- Modify: `src/cli/boxes/open.rs` (`open_root`, `open_box`), `src/cli/boxes/mod.rs` (the call path every `codescout box` invocation takes)
- Test: unit tests in `open.rs`; `tests/cli_box.rs`

**Interfaces:**
- Consumes: `flush(root, &Flusher::DeadSweep, …)` (Task 4), `read_records`, `chains`, `judge` (Task 2).
- Produces: the root view's lines `pending: <n> records of session <sid8>` (one per session) and `stuck: <path>: <reason>` (one per stuck chain), and the same `stuck:` lines at the end of a box's view for paths in that box. JSON: `"pending": [{"session":…,"records":…}]`, `"stuck": [{"path":…,"reason":…}]`.

- [ ] **Step 1: Write the failing tests:** `root_view_lists_pending_records_per_session`; `root_view_lists_a_stuck_path_with_its_commit_line`; `any_box_call_in_the_main_checkout_flushes_a_dead_sessions_old_records`; `a_box_call_in_a_linked_worktree_neither_flushes_nor_sweeps`; `an_existing_entry_deleted_by_hand_is_shown_stuck` (Review Focus 3).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::open` and `--test cli_box view` — FAIL.
- [ ] **Step 3: Implement.** The sweep runs before the view is built, so the view shows what is left. A sweep failure is one `sweep:` line in the view, never a failed view.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(box): views show pending and stuck batched paths; any box call flushes dead sessions`.

### Task 7: The companion `Stop` hook

**Files (repository `../claude-plugins/codescout-companion/`):**
- Create: `hooks/box-flush-stop.mjs`
- Modify: `hooks/hooks.json` (`Stop` list)
- Test: follow the pattern of an existing hook test in that repository's `tests/` (read one first); name it `tests/test-box-flush-stop.*`

**Interfaces:**
- Consumes: `codescout box flush --session <id> --json` (Task 4); the binary resolver in `hooks/lib.mjs` that `goal-stop-hook.mjs` uses.

- [ ] **Step 1: Probe.** Add a temporary `Stop` hook that appends its stdin to a file, run one Claude Code turn, and confirm the input carries `session_id` and `cwd`. Record the observed keys in the SDD ledger, then remove the probe. If `session_id` is absent, stop and report: D4 needs another source.
- [ ] **Step 2: Write the failing tests:** no record file → `codescout` is not run (assert with a fake binary that records calls); a record file of the session → one call with `--session <id>` and `CLAUDE_CODE_SESSION_ID=<id>` in its environment; a record file of another id with the same pid → one call; the fake binary exits 1 or hangs → the hook still prints `{"continue":true}` within its timeout and logs to `codescout-companion.log`.
- [ ] **Step 3: Run** the test — FAIL.
- [ ] **Step 4: Implement** `box-flush-stop.mjs`: read the input; resolve the main checkout with `git -C <cwd> rev-parse --path-format=absolute --git-common-dir` (parent of the common dir); look for `.codescout/state/batched/<session_id>.jsonl` or any record file whose lines carry the same `pid` as the session's registry row; run the flush with a 1.5 s timeout. Register it in `hooks.json` after `goal-stop-hook.mjs`.
- [ ] **Step 5: Run** — PASS. **Commit** in that repository `feat(hooks): box-flush-stop flushes a session's batched box writes at the end of a turn`.

### Task 8: Teaching text and integration

**Files:**
- Modify: `.codescout/harness.md` (§ Commit, check), `docs/conventions/shared-checkout-commit-sequence.md` (one short section: a batched box is the exception to "commit at once"), `src/cli/boxes/core.rs` (`CARD` only if 800 bytes allow), `src/main.rs` (`box` long help: `commit: batched`, `codescout box flush`)

- [ ] **Step 1:** Write the text: what `batched` does, when flush runs, what `pending` and `stuck` mean, and how to commit a stuck path by hand.
- [ ] **Step 2: Run** the prompt and budget tests: `scripts/with-slot.sh cargo test --lib -- prompts cli::boxes::core` — PASS.
- [ ] **Step 3: Commit** `docs(box): commit: batched and codescout box flush in the harness index and the commit sequence`.
- [ ] **Step 4: Integrate.** Rebase onto `experiments`, run `./scripts/gate.sh` once on that exact commit (`timeout_secs` set; a gate has hung once in a `rustc` test compile), then the landing at the operator's word.

## After the plan (operational, at the operator's word)

1. A release with the parser (`./scripts/rb.sh`), `/mcp` in every running session, and `scripts/release.sh codescout-companion` for Task 7.
2. Only then: `residuals` and `frictions` readmes change `commit: new-entries` to `commit: batched` (spec D7).
3. After a week: recount with the instrument of the spec's § Evidence (box commits per day; groups per session).
