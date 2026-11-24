# Batched boxes in a linked worktree Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A `commit: batched` box writes, records and flushes in a linked worktree, as an unbatched box does since E6a: the records live in the worktree's own `.codescout/state/batched/`, and the flush commits on the worktree's branch.

**Architecture:** The write gate of E6a (`derived_writes_open`: opted in, rollback switch not set) becomes the only worktree rule for every box; the batched exception goes. Nothing in the batch code moves, because `BATCH_DIR` is already joined to the root it is given (`src/cli/boxes/batch.rs:210,256`). The flush and the sweep stop refusing a worktree root, and the companion `Stop` hook looks for the session's records in every checkout of the repository, not only in the main one.

**Tech Stack:** Rust (tokio, serde_json), git, Node (the companion hook), bash (the hook's test).

**Spec:** the horizon entry `docs/trackers/ledgers/horizon/2026-11-23-batched-boxes-write-and-flush-in-a-linked-worktree-records.md`; `docs/superpowers/specs/2026-11-22-box-batched-commits-design.md` D3 to D6; `docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md` ruling R7. Seam facts read at `282898007`: recon entry `docs/trackers/streams/recon/2026-11-23-batched-worktree-the-scout-before-the-slice-settled-the-mcp.md`. Read the horizon entry and the recon entry before Task 1.

## Global Constraints

- The worktree rule after this plan: a box write in a linked worktree runs exactly when the write gate is open. A closed gate (not opted in, `CODESCOUT_DERIVED_WRITES=0`, opt-in unreadable) refuses every box, batched or not, with today's text that names the main checkout.
- The MCP route records and commits nothing for any box (`src/memory/intent/boxes.rs:154-219`, `"committed": false`). This plan does not change that.
- A batched entry belongs to the branch it was written on. No code writes or commits into another checkout than the one the call resolved.
- Agent-facing text states the current situation only, with no history words (`src/prompts/README.md`).
- Expected failures are `RecoverableError`; a `#[cfg(test)] mod` sits below every production item of its file; no new tool parameter.
- Targeted tests per commit: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>` (and `--test cli_box <filter>` for the binary tests), plus every repo-wide guard test of a file you touch. The full `./scripts/gate.sh` once, at integration (Task 6). Format with `./bundled/fmt-mine.sh`.
- Commit by named files: `git add <file>…`, then `git diff --cached --name-only`, then `git diff --cached`, then `git commit -m "…" -- <file>…`, as separate calls. Never `git add <directory>`, never `--no-verify`.
- Work in a linked worktree of `experiments` (branch `feat/batched-worktree-20261124`). The hook (Task 1) is a commit in `../claude-plugins`.

## Review Focus

1. A session launched in the main checkout writes a batched entry in a worktree (a `--project` or `workspace` pin): its turn's end must flush the worktree. Pinned by Task 1 case 3b.
2. One session has records in the main checkout and in a worktree: two flushes, each committing on its own branch. Pinned by Task 1 case 3c.
3. A closed gate still refuses a batched write in a worktree, word for word. Pinned by Task 2 (`a_batched_box_in_a_worktree_with_the_gate_closed_is_refused_naming_the_main_checkout`) and the existing rollback-switch binary test.
4. A split add (`entry_cap`) in a batched box: the index and every child are recorded, and one flush commits them all. Pinned by Task 2 (`a_split_add_in_a_batched_box_records_the_index_and_every_child`).
5. A held session in a worktree: the flush there commits nothing, because `refs/holds/*` lives in the shared git directory. Pinned by Task 4 (`a_flush_in_a_worktree_keeps_a_held_sessions_records`).

---

### Task 1: The `Stop` hook flushes every checkout that holds the session's records

The hook change is safe to ship first: until Task 2 lands, no worktree holds records, so it finds only the main checkout, as today.

**Files:**
- Modify: `../claude-plugins/codescout-companion/hooks/box-flush-stop.mjs` (`mainCheckout` at `:52-58`, `main` at `:172-260`)
- Test: `../claude-plugins/codescout-companion/hooks/box-flush-stop.test.sh` (case 3 at `:78-81`)

**Interfaces:**
- Produces: `checkouts(cwd) -> string[]`, the paths of `git worktree list --porcelain` run in `cwd` (`worktree <path>` lines), main checkout first; `[]` when git fails.
- `main` runs `codescout box flush --project <root> --session <sid> --json` once per root whose `.codescout/state/batched/` passes `hasSessionRecords` (unchanged), in the order of `checkouts`, one after another, under the one deadline `waitMs()` measured from the first spawn. A root not started before the deadline is logged (`flush of <root> not started: deadline`) and left for the next turn. `judge` and the `systemMessage` logic are unchanged; with two flushes, the messages are joined with `; `.

- [ ] **Step 1: Write the failing cases** in `box-flush-stop.test.sh`, replacing case 3:
  - `3`: records only in the main checkout, `cwd` = the worktree → one call, `ARGV: box flush --project $REPO --session sess-a --json` (today's expectation, kept).
  - `3b`: records only in the worktree's `.codescout/state/batched/sess-a.jsonl`, `cwd` = the main checkout → one call, `ARGV: box flush --project $WT --session sess-a --json`.
  - `3c`: records in both → two `ARGV:` lines, `$REPO` first, then `$WT`.
- [ ] **Step 2: Run** `bash codescout-companion/hooks/box-flush-stop.test.sh` in `../claude-plugins`. Expected: 3b and 3c FAIL, the rest PASS.
- [ ] **Step 3: Implement** `checkouts(cwd)` and the loop in `main`. Keep `mainCheckout` only if another caller needs it; `resolveCodescoutBinary(root)` stays per root. Update the file's header comment: records live in the batched folder of the checkout that wrote them.
- [ ] **Step 4: Run** the test file again. Expected: every case PASS.
- [ ] **Step 5: Commit** in `../claude-plugins`: `feat(hooks): box-flush-stop flushes the batched records of every checkout of the repository, not only the main one`.

### Task 2: One worktree rule for every box: the write gate

**Files:**
- Modify: `src/memory/intent/boxes.rs` (delete `box_is_batched` `:121-138` and `box_write_runs_in_a_worktree` `:139-147`; doc of `DocDoor::root` `:50-53`)
- Modify: `src/cli/boxes/write.rs` (`worktree_write_refusal_with` `:610-622`: `if write_gate_is_open(&wt, writes_off) { return None; }`; its doc `:590-600`; the import at `:70`)
- Modify: `src/tools/memory/intent.rs` (`refuse_box_write_in_a_worktree`: `if doc.derived_writes_open(ctx).await { return Ok(()); }` at `:535`; its doc `:495-520`)
- Test: `src/cli/boxes/write.rs` tests (`a_batched_box_in_a_linked_worktree_is_still_refused` `:5391`), `src/tools/memory/tests/intent.rs` (`a_batched_box_in_a_linked_worktree_is_still_refused` `:1869`)

**Interfaces:**
- Consumes: `door::worktree_testkit::{session, snapshot}`, `write.rs` test helpers `add`, `add_through`, `rec(sid)`, `rewrite_run`, `worktree_refusal_output`.
- Produces: `worktree_write_refusal(root, key, verb) -> Option<Refusal>` and `worktree_write_refusal_with(.., writes_off)` keep their signatures; they now return `None` in a worktree exactly when the gate is open, whatever the box's `commit` mode. Task 3 uses `worktree_write_refusal`.

- [ ] **Step 1: Write the failing tests** in `write.rs` tests, replacing `a_batched_box_in_a_linked_worktree_is_still_refused`:
  - `a_batched_add_in_a_worktree_records_in_the_worktree_and_leaves_main_alone`: `session(Some("batched"), &[])`; `add` in `s.wt` with `rec("sess-w")`. Assert exit 0 and the `PENDING` line; the entry file exists under `s.wt`; `s.wt/.codescout/state/batched/sess-w.jsonl` holds one record whose `path` is the entry's repo-relative path and whose `pre` is `absent`; `s.main/.codescout/state/batched` holds no file for `sess-w`; `snapshot(&s.main)` is unchanged; `git rev-parse HEAD` in `s.wt` is unchanged (nothing committed).
  - `now_edit_and_close_of_a_batched_entry_in_a_worktree_record_their_writes`: after the add above, `rewrite_run` `now`, `edit`, `close` in `s.wt` with `rec("sess-w")`. Assert each answers `PENDING`, and the record file holds 4 lines whose `pre`/`post` chain links (each `pre` equals the previous `post`).
  - `a_batched_box_in_a_worktree_with_the_gate_closed_is_refused_naming_the_main_checkout`: `worktree_write_refusal_with(&s.wt, "k", "add", true)` equals `Some(worktree_refusal("k", "add", &linked_worktree(&s.wt).unwrap()))`; with `false` it is `None`.
  - `a_split_add_in_a_batched_box_records_the_index_and_every_child`: the batched session fixture with `entry_cap: 200` in the readme (extend `worktree_testkit::session` with the readme line if it takes none). Add a body of an intro and two `## ` sections, each under 200 B, total over 200 B, in `s.wt` with `rec("sess-w")`. Assert 3 records (two children, one index), each `pre` `absent`; each child's recorded `post` equals `batch::blob_read(&s.wt, <child rel>)` (so the `**Part of:**` line is inside the recorded bytes).
- [ ] **Step 2: Write the failing MCP test** in `tools/memory/tests/intent.rs`, replacing `a_batched_box_in_a_linked_worktree_is_still_refused`: `a_batched_box_add_in_a_linked_worktree_writes_the_worktree_entry_and_is_not_committed`: with the `batched` fixture of `with_a_doc_tool`, `memory(action="add", box=…)` in the worktree answers `"committed": false`, the file is under the worktree, the main checkout's box folder is unchanged.
- [ ] **Step 3: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib cli::boxes::write` and `… tools::memory`. Expected: the new tests FAIL with the worktree refusal.
- [ ] **Step 4: Implement** the three call-site changes and delete `box_is_batched` and `box_write_runs_in_a_worktree`. Rewrite the doc comments at the listed lines to state the one rule (gate open → the write runs in the worktree, and a batched box records in the worktree's state folder).
- [ ] **Step 5: Run** the two filters again, plus `… cli::boxes` and the binary test `the_rollback_switch_refuses_a_box_write_in_an_opted_in_linked_worktree_through_the_binary`. Expected: PASS.
- [ ] **Step 6: Commit** — `feat(boxes): a batched box writes and records in a linked worktree when the write gate is open; the gate is the one worktree rule`.

### Task 3: Script verbs of a batched box ask the same gate

**Files:**
- Modify: `src/cli/boxes/run_verb.rs` (`:367-379`)
- Test: `src/cli/boxes/run_verb.rs` tests (`a_script_verb_of_a_batched_box_is_refused_in_a_linked_worktree` `:1159`, fixture `batched_repo`, helper `session(sid)` `:1060`)

**Interfaces:**
- Consumes: `super::write::worktree_write_refusal(root, key, verb)` (Task 2).

- [ ] **Step 1: Write the failing tests**, replacing the test at `:1159`:
  - `a_script_verb_of_a_batched_box_runs_in_an_opted_in_worktree_and_records_there`: a batched, opted-in repo with a linked worktree; the script verb that creates one entry, run in the worktree with `session("sess-w")`. Assert exit 0, `PENDING`, one record in the worktree's batched folder, none in the main checkout's.
  - `a_script_verb_of_a_batched_box_is_refused_in_a_worktree_whose_gate_is_closed`: same, not opted in. Assert the refusal text of `worktree_refusal_text` and that the verb did not run (no file created).
  - Keep the existing assertion that an unbatched box's script verb runs in a worktree.
- [ ] **Step 2: Run** `… cargo test --lib cli::boxes::run_verb`. Expected: the first new test FAILS.
- [ ] **Step 3: Implement**: for a batched box, refuse only when `worktree_write_refusal(root, key, verb)` is `Some`, worded as today (reason, then the hint on the next line). Update the comment at `:367-369`.
- [ ] **Step 4: Run** the filter again. Expected: PASS.
- [ ] **Step 5: Commit** — `feat(boxes): a batched box's script verbs run in a linked worktree when the write gate is open`.

### Task 4: Flush and sweep run in a worktree, on the worktree's own records

**Files:**
- Modify: `src/cli/boxes/flush.rs` (delete the refusal block in `flush_run_at` `:805-815` and `worktree_refusal` `:750-762`)
- Modify: `src/cli/boxes/pending.rs` (`sweep_at` `:261-262`: drop the `linked_worktree` test)
- Test: `src/cli/boxes/pending.rs` tests (`a_box_call_in_a_linked_worktree_neither_flushes_nor_sweeps` `:459`), `tests/cli_box.rs` (`flush_in_a_linked_worktree_is_refused_naming_the_main_checkout` `:5697`, `a_view_in_a_linked_worktree_neither_flushes_nor_sweeps` `:5930`, `a_batched_box_in_a_linked_worktree_of_an_opted_in_checkout_is_still_refused_through_the_binary` `:7252`, fixture `opted_in_worktree`, helper `boxed_at(fx, dir, session, args)`)

**Interfaces:**
- Consumes: `flush(root, &Flusher::Session { id, pid }, liveness, held, now)`; `Liveness::{Live { pid }, Dead, Unknown}`.

- [ ] **Step 1: Write the failing tests:**
  - `pending.rs`: replace the test at `:459` with `a_box_call_in_a_linked_worktree_sweeps_that_worktrees_dead_records`: a dead, quiet session's record in the worktree's batched folder is committed on the worktree's branch by `sweep_at(&wt, …)`; the main checkout's `HEAD` does not move; a dead session's record in the main checkout is not touched by that call.
  - `pending.rs` or `flush.rs` tests: `a_flush_in_a_worktree_keeps_a_held_sessions_records`: a record in the worktree, `refs/holds/<sid>` created in the main checkout (`git update-ref`); `flush(&wt, Session{sid}, …, held = |sid| hold_exists(&wt, sid), …)` commits nothing and keeps the record.
  - `tests/cli_box.rs`: replace `:7252` with `a_batched_add_in_a_linked_worktree_is_flushed_on_the_worktrees_branch_through_the_binary`: `opted_in_worktree("commit: batched\n")`; `boxed_at(&fx, &wt, Some("sess-w"), ["l", "add", …])` exits 0 and prints the `pending:` line; then `boxed_at(&fx, &wt, Some("sess-w"), ["flush"])` exits 0; `git -C <wt> log -1 --name-only` names the entry file and has the `Session-Id: sess-w` trailer; the main checkout's `HEAD` and box folder are unchanged; the worktree's record file is gone.
  - `tests/cli_box.rs`: replace `:5697` with `flush_in_a_linked_worktree_with_no_records_commits_nothing` (exit 0, no new commit on either branch), and `:5930` with `a_view_in_a_linked_worktree_sweeps_only_that_worktree`.
  - Keep `flush_help_is_answered_in_a_linked_worktree` unchanged.
- [ ] **Step 2: Run** `… cargo test --lib cli::boxes::pending`, `… cli::boxes::flush`, and `… --test cli_box worktree`. Expected: the new tests FAIL (refusal, or no sweep).
- [ ] **Step 3: Implement** the two deletions. Remove `worktree_refusal` from `flush.rs` and every import it leaves unused.
- [ ] **Step 4: Run** the three filters again. Expected: PASS.
- [ ] **Step 5: Commit** — `feat(boxes): flush and the sweep run in a linked worktree on that worktree's own records, and commit on its branch`.

### Task 5: The texts say the one rule

**Files:**
- Modify: `src/cli/boxes/core.rs` (`end` summary `:58`, the card line `:155`), `src/main.rs:245`, `src/prompts/guides/librarian.md:440-450`, `src/cli/boxes/end.rs:10,545`, `src/tools/memory/intent.rs:511`, `src/cli/boxes/flush.rs` (module doc, if it names the main checkout as the only home of records)
- Modify: `docs/superpowers/specs/2026-11-22-box-batched-commits-design.md` (D6, and D4's "takes the main checkout of the git repository at `cwd` as the project root")
- Modify: the horizon entry (status `adopted`, `**Promoted to:**` this plan)

- [ ] **Step 1: Rewrite** each listed text to state: in a linked worktree a box write runs when the checkout has opted in to the derived index and `CODESCOUT_DERIVED_WRITES` is not `0`; a batched box records in that worktree's `.codescout/state/batched/` and its flush commits on the worktree's branch; the turn-end hook flushes every checkout that holds the session's records. Card line: `A linked worktree writes when opted in (derived index); a batched box flushes on that worktree's branch.` (keep it one line).
- [ ] **Step 2: Amend the spec**: in D6 replace the decision with the rule above, citing this plan and the horizon entry; in D4 replace "takes the main checkout … as the project root" with "looks in every checkout of the repository (`git worktree list`)". Edit by heading (`edit_file` on `### D6: …`); if the file is librarian-managed, use `codescout doc update <id>` with `body_edits`.
- [ ] **Step 3: Run** `… cargo test --lib prompts` and `… cli::boxes::core` (the card and summary pins). Expected: PASS after updating any pinned string to the new text.
- [ ] **Step 4: Commit** the Rust and prompt texts and the spec — `docs(boxes): the worktree rule is the write gate for every box; batched records live in the checkout that wrote them`.
- [ ] **Step 5: Close the horizon entry**: `codescout box horizon close 2026-11-23-batched-boxes-write-and-flush-in-a-linked-worktree-records adopted --text reason -` with `**Promoted to:** [[2026-11-24-batched-boxes-in-a-linked-worktree]]`; run the git line it prints.

### Task 6: Integrate, gate, review, release

- [ ] **Step 1:** Rebase `feat/batched-worktree-20261124` on `experiments`; post a notice (`post_notice`) naming the branch and the files of Tasks 2 to 4 before the merge.
- [ ] **Step 2:** `TMPDIR=/dev/shm ./scripts/gate.sh` with `run_in_background=true`; end the turn and wait for the wake.
- [ ] **Step 3:** Whole-branch review by a fresh Opus reviewer that loads `codescout-companion:reconnaissance` itself; one fix wave.
- [ ] **Step 4:** Merge into `experiments`. Release the companion (`../claude-plugins/scripts/release.sh codescout-companion`) and rebuild the binary (`./scripts/rb.sh`), then `/mcp`.
- [ ] **Step 5: Live check**: in a linked worktree of this repository, `codescout box frictions note --title "probe" --tool none` with a session id prints `pending:`; end the turn; `git -C <wt> log -1` shows the flush commit on the worktree's branch. Then drop the probe entry (`codescout box frictions close <key> dropped`) and remove the probe worktree.

## Left open (not in this plan)

- A worktree on a detached `HEAD` (the `mutation-slot-*` worktrees): a flush there commits on the detached `HEAD`, and `git worktree remove --force` loses it. An unbatched add already behaves so since E6a.
- `git worktree remove` without `--force` refuses a worktree with untracked or modified files (git's documented rule), so pending entry files protect their worktree. Not tested here.
- Unbatched script verbs have no worktree refusal at all, even with the gate closed (`run_verb.rs`, unchanged by E6a). Not changed here.
