# Box Entries Across Branches (codescout part) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Box entries keep travelling with their branch, but a layout move on the target branch no longer strands them, and a checkout that drifted onto a spent branch stops collecting entries.

**Architecture:** One resolver names the target branch (tracked override, else `origin/HEAD`). `box mv --apply` appends each move to `docs/boxes/moves.toml`, and is allowed only from the target's tip. `box relayout` replays the target's map on a branch with `box mv`'s own plan. `box merge-entry` is a git merge driver that merges an entry's log, status and appended body. A guard beside the existing `codescout.boxCommit` veto refuses box commits on a spent branch and warns off the target branch.

**Tech Stack:** Rust (codescout CLI, `src/cli/boxes/`), git plumbing through the existing `Git` helper (`src/cli/boxes/commit.rs`), `toml`, `serde`.

**Spec:** the design "Box entries across branches", sections 4.0, 4.1, 4.3, 4.4 and 4.6 (target resolution, move map, relayout, merge-entry driver, drift guard). It lives in the repository that asked for this work; its other sections are that repository's own plan.

## Global Constraints

- Work in this worktree: `.worktrees/box-across-branches`, branch `feat/box-entries-across-branches`, cut from `experiments` at `704286758`. Never commit on `experiments` directly; merge into it ff-only when done.
- Targeted tests per task: `scripts/with-slot.sh cargo test <filter>`. `./scripts/gate.sh` once, at the end (Task 6).
- Every new test carries a `// mutation: <the fault it catches>` line above it, as every test in `src/cli/boxes/mv.rs` does.
- The target branch resolves in this order: the override `target` in table `[branch]` of `.codescout/box/roles.toml`; else `refs/remotes/origin/HEAD` (the local branch of that name when it exists, else `origin/<name>`); else none.
- With no target branch: the guard, the `box mv` limit and the notes are off.
- The move map file is `docs/boxes/moves.toml`. Records are append-only, in move order.
- The spent test uses **zero-context** patch IDs (`git patch-id --stable` over `-U0` diffs), never default `git cherry`.
- A refusal is a `NOT DONE — <reason>` line, as every box verb's; agent-facing text states the current situation only, no history.
- **Surface cost (codescout IRON LAW):** this adds three reserved keys, `target`, `relayout` and `merge-entry` (cost: A simplicity, D tokens in the root help). Worth it because each is one job with no existing verb that does it: `merge-entry` must be a command git can call, and `relayout` is the only safe way to replay moves with their citation rewrites.
- Commit message style: `feat(box): ...` / `test(box): ...`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Push nothing.

## Review Focus

1. **A hand-edited log line that `LogItem::parse` rejects.** The driver keeps it as an opaque line in the union and never drops it; it is not a status transition. Test in Task 4.
2. **An entry with CRLF line ends, or with no final newline.** The driver's "only appended" test and its output keep the target's line ends and do not invent a conflict. Test in Task 4.
3. **`box relayout --apply` in a checkout with uncommitted files under a collection it moves.** Refused with the list of paths, as `box mv` refuses. Test in Task 3.
4. **A detached `HEAD`** (as in `merge-dev`'s temporary worktree). The guard neither refuses nor warns; the resolver still answers. Test in Task 5.
5. **A `moves.toml` on the target that does not parse.** `relayout` and the "layout behind" note say the file is unreadable and name it; they never treat it as an empty map. Tests in Tasks 3 and 5.

---

### Task 1: The target-branch resolver and `codescout box target`

**Files:**
- Create: `src/cli/boxes/target.rs`
- Modify: `src/cli/boxes/roles.rs` (read table `[branch]`), `src/cli/boxes/mod.rs` (module, dispatch in `show`, `usage_input`, `run`; read-only JSON), `src/cli/boxes/root.rs` (`RESERVED_KEYS` gains `target`, `relayout`, `merge-entry`), `src/cli/boxes/core.rs` (`ROOT_HELP` line), `src/cli/boxes/open.rs` (`state_line` gains `target: <branch> (<source>)`)
- Test: `src/cli/boxes/target.rs` (`mod tests`), `src/cli/boxes/open.rs` (state-line test)

**Interfaces:**
- Produces:
  - `pub(crate) enum TargetSource { Override, OriginHead }` (`Display`: `override`, `origin/HEAD`)
  - `pub(crate) struct TargetBranch { pub branch: String, pub source: TargetSource }` — `branch` is a local branch name or `origin/<name>`
  - `pub(crate) fn resolve_target(root: &Path) -> anyhow::Result<Option<TargetBranch>>`
  - `pub(crate) fn override_differs(root: &Path, t: &TargetBranch) -> anyhow::Result<Option<String>>` — `Some(origin_head)` when the override is set and `origin/HEAD` names another branch
  - `pub fn target_override(root: &Path) -> Option<String>` in `roles.rs`
  - `codescout box target [--json]` prints `target: dev (origin/HEAD)` or `target: none (no override in .codescout/box/roles.toml, no origin/HEAD)`; `--json`: `{"target": "dev", "source": "origin/HEAD"}` or `{"target": null, "source": null}`

- [ ] **Step 1: Write the failing tests** in `target.rs` with a temp repository built by `git init`, a bare `origin` and `git remote set-head`:
  - `the_override_wins_over_origin_head`: roles `[branch]\ntarget = "main"`, `origin/HEAD` → `dev`; assert `branch == "main"`, `source == Override`, and `override_differs(..) == Some("dev")`.
  - `origin_head_names_the_local_branch`: no override, local `dev`, `origin/HEAD` → `origin/dev`; assert `branch == "dev"`, `source == OriginHead`.
  - `origin_head_without_a_local_branch_names_the_remote`: no local `dev`; assert `branch == "origin/dev"`.
  - `no_override_and_no_origin_head_is_none`: assert `resolve_target(..)? == None`.
  - `box_target_json_names_branch_and_source`: run the verb; assert stdout is `{"target":"dev","source":"origin/HEAD"}` plus newline.
  - In `open.rs`: `the_state_line_names_the_target_branch`: assert the state line contains `target: dev (origin/HEAD);`; and `the_state_line_says_when_the_override_differs`: override `main`, `origin/HEAD` → `dev`; assert it contains `target: main (override; origin/HEAD is dev);`. The root view is the once-per-session place the spec (4.0) asks for.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test cli::boxes::target` — Expected: FAIL (module missing).
- [ ] **Step 3: Implement** the interfaces above. `resolve_target` uses `git symbolic-ref --short refs/remotes/origin/HEAD` and `git show-ref --verify --quiet refs/heads/<name>`, through the `Git` helper of `commit.rs` (make `Git::run` `pub(super)` if needed, not a second git runner). Wire `target` as a reserved key with no box, answered in the sync `show` path like `help`; add `codescout box target  the branch finished work merges into (codescout box help target)` to `ROOT_HELP`.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test cli::boxes::target cli::boxes::open cli::boxes::root` — Expected: PASS, including `every_core_verb_and_every_reserved_key_is_reserved`.
- [ ] **Step 5: Commit** `feat(box): resolve the target branch (override, else origin/HEAD) and show it`.

### Task 2: The move map and the `box mv` limit

**Files:**
- Create: `src/cli/boxes/moves.rs`
- Modify: `src/cli/boxes/mv.rs` (`mv`: limit before `apply`, record after; `Plan::touched` and the commit line include `docs/boxes/moves.toml`; `MV_USAGE` names the record and the limit)
- Test: `src/cli/boxes/moves.rs`, `src/cli/boxes/mv.rs` (`mod tests`, reuse `fixture`, `run`, `read`)

**Interfaces:**
- Consumes: `resolve_target` (Task 1).
- Produces:
  - `pub(crate) const MOVES_FILE: &str = "docs/boxes/moves.toml";`
  - `#[derive(Serialize, Deserialize)] pub(crate) struct MoveRecord { pub id: String, pub from: String, pub to: String, pub date: NaiveDate }` — `from`/`to` are full addresses as `Address` displays them (`<box>/<collection>`, groups included)
  - `pub(crate) fn parse_moves(text: &str) -> anyhow::Result<Vec<MoveRecord>>` — TOML array of tables `[[move]]`; empty text → empty vec; any other parse failure → error naming `docs/boxes/moves.toml`
  - `pub(crate) fn moves_at(root: &Path, rev: &str) -> anyhow::Result<Vec<MoveRecord>>` — `git show <rev>:docs/boxes/moves.toml`; a missing file at that rev → empty vec
  - `pub(crate) fn append_move(root: &Path, rec: &MoveRecord) -> anyhow::Result<()>`
  - `pub(crate) fn move_id(index: usize, from: &str, to: &str, date: NaiveDate) -> String` — first 12 hex chars of SHA-256 of `"{index}\n{from}\n{to}\n{date}"`, `index` the record's 0-based place in the map (a unique id for each record, also for A→B, B→A, A→B on one day)
  - `pub(crate) fn move_allowed(root: &Path) -> anyhow::Result<Result<(), String>>` — `Ok(Err(reason))` when refused

- [ ] **Step 1: Write the failing tests**:
  - `moves.rs`: `parse_and_render_round_trip` (two records keep order); `an_unparsable_map_is_an_error_that_names_the_file`; `a_missing_map_at_a_rev_is_empty`.
  - `mv.rs`: `apply_appends_one_record_with_full_addresses` — `run(r, &["runtime/recon", "codescout", "--apply"])` → `moves.toml` holds one record `from = "runtime/recon"`, `to = "codescout/recon"` (the box-only destination resolved), today's date, `id == move_id(..)`; and the printed commit line includes `docs/boxes/moves.toml`.
  - `a_dry_run_writes_no_record`.
  - `a_second_move_appends_after_the_first`.
  - `mv_is_refused_on_a_branch_with_a_code_commit`: target `dev` via `origin/HEAD`; branch off `dev` with a commit to `src/x.rs`; assert exit 2, stdout contains `NOT DONE` and names the target; nothing moved.
  - `a_box_only_series_off_the_target_tip_may_move`: branch at `dev`'s tip plus one earlier `box mv` commit; assert exit 0.
  - `with_no_target_branch_mv_has_no_limit`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test cli::boxes::moves cli::boxes::mv` — Expected: the new tests FAIL.
- [ ] **Step 3: Implement.** `move_allowed`: no target → allowed; else allowed only when `git merge-base --is-ancestor <target> HEAD` holds and every path of `git log --format= --name-only <target>..HEAD` starts with `docs/boxes/` or `.codescout/`. Refusal text: `box mv runs only from the tip of <target>: this branch holds <n> commit(s) outside docs/boxes and .codescout; move the collection on a branch cut from <target>`. In `mv()`: check after the lock and before the dirty check; append the record after `apply` succeeds.
- [ ] **Step 4: Run** the same command — Expected: PASS, and every older `mv.rs` test still passes (their fixtures have no `origin`, so no target, so no limit).
- [ ] **Step 5: Run** `scripts/with-slot.sh cargo test cli::boxes::check` — Expected: PASS; add `a_moves_file_under_docs_boxes_is_not_a_problem` if `check` reports the file, and make `check` and the listings skip `MOVES_FILE`.
- [ ] **Step 6: Commit** `feat(box): box mv records each move in docs/boxes/moves.toml and runs only from the target's tip`.

### Task 3: `codescout box relayout`

**Files:**
- Create: `src/cli/boxes/replay.rs` (the verb; the name avoids `librarian::lifecycle::relayout`, which is another module)
- Modify: `src/cli/boxes/mv.rs` (split `plan` into `plan_scoped(root, from, to, scope: Option<&BTreeSet<String>>)`; `plan` calls it with `None`; make `plan_scoped`, `apply`, `Plan` and `Plan::touched` `pub(super)`), `src/cli/boxes/mod.rs` (dispatch like `mv`: async in `run`, help in `show` and `usage_input`), `src/cli/boxes/core.rs` (`ROOT_HELP`)
- Test: `src/cli/boxes/replay.rs`

**Interfaces:**
- Consumes: `resolve_target` (Task 1); `moves_at`, `parse_moves`, `MOVES_FILE` (Task 2); `plan_scoped`, `apply`, `Plan::touched` (this task, in `mv.rs`).
- Produces: `pub(super) async fn relayout_run(args: &BoxArgs, cwd: &Path) -> Evaluated`; usage `codescout box relayout [--to <ref>] [--apply] [--json]`; `--to` defaults to the target branch (no target and no `--to` → refused). JSON: `{"due": [{"id","from","to"}], "skipped": n, "rewrites": n, "by_hand": [[path, line]], "applied": bool}`.

- [ ] **Step 1: Write the failing tests** (fixture: a repository whose `dev` ran `box mv runtime/recon codescout/recon --apply` and committed it, and a branch cut before that move):
  - `a_dry_run_lists_the_due_move_and_writes_nothing`.
  - `apply_moves_the_collection_and_copies_the_targets_map`: after `--apply`, `docs/boxes/codescout/recon/` holds the branch's entries and `moves.toml` equals `git show dev:docs/boxes/moves.toml` byte for byte.
  - `a_record_whose_from_is_absent_is_skipped`: rerun after apply → exit 0, `due` empty.
  - `citations_are_rewritten_only_in_files_the_branch_changed`: a file the branch edited since the merge base now cites `[[codescout-recon]]`; a file the branch did not touch still cites `[[runtime-recon]]`.
  - `an_existing_destination_takes_the_entries_file_by_file`: the branch already has `codescout/recon/e9.md`; after apply both `e9.md` and the moved entries are there.
  - `a_name_on_both_sides_is_refused_and_named`.
  - `uncommitted_files_under_a_moved_collection_are_refused` (Review Focus 3): exit 2, stdout names the path.
  - `an_unreadable_map_on_the_target_is_refused_and_named` (Review Focus 5).
  - `by_hand_items_are_reported_and_do_not_refuse`: a frontmatter line names the old place → listed under `by_hand`, exit 0.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test cli::boxes::replay` — Expected: FAIL.
- [ ] **Step 3: Implement.** Due = record whose `from` dir exists here and whose `to` dir does not, or whose `to` dir exists but holds none of `from`'s file names. Scope = `git diff --name-only $(git merge-base HEAD <ref>) HEAD` plus the files of the collections being moved. Take the write lock once (`lock(root, "box relayout")`), plan every due move in order, run the dirty check over the union of `touched()`, apply in order, then write `<ref>`'s `moves.toml` text. Commit nothing; print one commit line: `git commit -m 'docs(boxes): relayout to <ref>'s layout' -- <paths>`.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test cli::boxes::replay cli::boxes::mv` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): box relayout replays the target's recorded moves on a branch`.

### Task 4: `codescout box merge-entry` (git merge driver)

**Files:**
- Create: `src/cli/boxes/merge_entry.rs`
- Modify: `src/cli/boxes/mod.rs` (dispatch: sync, no box key, four positional paths), `src/cli/boxes/core.rs` (`ROOT_HELP`, with the `.gitattributes` and `git config` lines in `codescout box help merge-entry`)
- Test: `src/cli/boxes/merge_entry.rs`

**Interfaces:**
- Produces:
  - `pub(crate) struct Merged { pub text: String, pub clean: bool }`
  - `pub(crate) fn merge_entry(base: &str, ours: &str, theirs: &str) -> Merged` — pure; `ours` is the branch being merged into (`%A`), `theirs` the incoming one (`%B`)
  - CLI `codescout box merge-entry <base> <ours> <theirs> [<path>]`: writes `Merged.text` to `<ours>`, exit 0 when clean, 1 otherwise. A file with no frontmatter or without `kind: entry` → the result of `git merge-file -p <ours> <base> <theirs>` and its exit status (0 clean, 1 conflict).
  - Help text names the setup: `.gitattributes`: `docs/boxes/**/*.md merge=box-entry`; `git config merge.box-entry.driver "codescout box merge-entry %O %A %B %P"`.

- [ ] **Step 1: Write the failing tests** (pure, on strings; reuse `LogItem::parse` and `crate::markdown::frontmatter::{parse, replace_scalar_line, splice_list_key, replace_body}`):
  - `log_is_the_union_sorted_by_date_target_first_on_a_tie`.
  - `status_status_since_and_closed_come_from_the_latest_transition`: ours `open -> fixed` on 2026-12-13 with `closed`; theirs only an `edited:` line on 2026-12-12 → result `status: fixed`, `closed` kept.
  - `the_older_side_never_reopens_a_fixed_entry` (anti-goal): theirs has `status: open` and no transition after base → result `fixed`.
  - `two_transitions_on_one_date_that_differ_conflict`: `clean == false`.
  - `another_key_changed_both_ways_conflicts`; `another_key_changed_one_way_is_taken`.
  - `appended_notes_from_both_sides_are_kept_target_first`.
  - `the_closed_section_stays_last`: ours appended `## Closed`; theirs' note lands before it.
  - `an_edit_inside_the_base_body_keeps_markers`.
  - `no_base_never_counts_as_appended`: `base == ""` → bodies not joined, `clean == false`, frontmatter still merged.
  - `an_unparsable_log_line_is_kept` (Review Focus 1).
  - `crlf_and_no_final_newline_merge_clean` (Review Focus 2).
  - `a_non_entry_falls_back_to_merge_file` (CLI test with temp files).
  - `a_fixed_entry_and_a_branch_note_merge_clean`: a neutral fixture of the shape that conflicted in practice, inlined as strings: base, `dev` and branch versions of one bug entry, where `dev` closed it (`status: fixed`, a `## Closed` section) and the branch appended a "Checked" note. Assert clean, `status: fixed`, the branch's note present, `## Closed` last.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test cli::boxes::merge_entry` — Expected: FAIL.
- [ ] **Step 3: Implement** `merge_entry`. Start from `ours` and edit it with the line-preserving helpers, so layout and key order stay the target's. "Only appended": the side's body starts with the base body with its trailing whitespace trimmed. A body conflict uses `git merge-file -p` markers labelled `ours`, `base`, `theirs`.
- [ ] **Step 4: Run** the same command — Expected: PASS.
- [ ] **Step 5: Verify with git itself**: in a temp repository with the `.gitattributes` line and `-c merge.box-entry.driver=...`, `git merge-tree --write-tree` of two branches that appended to one entry reports no conflict (test `git_merge_tree_runs_the_driver`).
- [ ] **Step 6: Commit** `feat(box): box merge-entry, a git merge driver for box entries`.

### Task 5: The drift guard

**Files:**
- Modify: `src/cli/boxes/target.rs` (guard functions), `src/cli/boxes/commit.rs` (`commit_with`: refusal after the veto), `src/cli/boxes/flush.rs` (`commit_eligible`: refusal before `commit_blobs`), `src/cli/boxes/record.rs` (`record_or_commit`: refusal beside the batched veto), `src/cli/boxes/run_verb.rs` (`conclude` prints the notes after a commit or a record)
- Test: `src/cli/boxes/target.rs`, `src/cli/boxes/commit.rs`, `src/cli/boxes/flush.rs`

**Interfaces:**
- Consumes: `resolve_target` (Task 1), `moves_at` (Task 2).
- Produces:
  - `pub(super) fn spent_refusal(root: &Path) -> anyhow::Result<Option<String>>` — `Some(reason)` when the branch is spent
  - `pub(super) fn branch_notes(root: &Path) -> Vec<String>` — at most two lines: not on the target; layout behind (or the map unreadable)

- [ ] **Step 1: Write the failing tests**:
  - `a_branch_whose_code_commits_all_have_twins_is_spent`: the twin on the target has **different context lines** (another edit above the hunk landed first), so default `git cherry` marks it `+`; assert `Some(reason)` naming the branch and the target.
  - `a_branch_with_no_code_commit_is_not_spent` (anti-goal).
  - `a_branch_with_one_unique_code_commit_is_not_spent`.
  - `a_detached_head_is_neither_refused_nor_noted` (Review Focus 4).
  - `notes_say_off_target_and_layout_behind`: two lines, exact text `box: this checkout is on <b>, not <t>; the entry travels with <b>` and `box: this branch's layout is <n> move(s) behind <t>; run codescout box relayout`.
  - `an_unreadable_target_map_is_named_in_the_notes` (Review Focus 5).
  - `commit_with_refuses_on_a_spent_branch_and_leaves_the_file` (in `commit.rs`).
  - `flush_refuses_on_a_spent_branch_and_keeps_the_records` (in `flush.rs`).
  - `scratch_promotion_on_a_spent_branch_is_not_committed` (in `scratch.rs` tests; promotion files through an `add`, so it reaches `commit_with`): the target entry stays in the working tree and the answer carries `target_not_committed`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test cli::boxes::target cli::boxes::commit cli::boxes::flush cli::boxes::scratch` — Expected: the new tests FAIL.
- [ ] **Step 3: Implement.** Spent: base = `merge-base HEAD <target>`; code commits = `git rev-list --no-merges <base>..HEAD -- . ':!docs/boxes'`; none → not spent. Their files = the union of their paths outside `docs/boxes`. Branch IDs = `git log -p -U0 --no-merges --format='commit %H' <base>..HEAD -- <files>` piped into `git patch-id --stable`; target IDs = the same over `<base>..<target> -- <files>`. Spent when every branch ID is among the target IDs. Two `git log` runs per write, limited to the branch's own files. Refusal reason: `<branch> is spent: its <n> code commit(s) are all on <target>; box entries filed here never reach <target> by a merge of new work. Switch to <target> or merge <branch>, then file again`.
- [ ] **Step 4: Run** the same command plus `scripts/with-slot.sh cargo test cli::boxes::record cli::boxes::run_verb` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): refuse box commits on a spent branch and note an off-target or behind layout`.

### Task 6: Surfaces, gate and merge

**Files:**
- Modify: any prompt surface or guide that lists the box verbs or describes `box mv` (find with `grep -rn "box mv\|codescout box help" src/prompts docs/conventions .codescout/system-prompt.md`), per `src/prompts/README.md`.

- [ ] **Step 1:** Update each surface found so it names `target`, `relayout` and `merge-entry` in one line each, current state only.
- [ ] **Step 2: Run** `./scripts/gate.sh` — Expected: it ends green (fmt, clippy both feature sets, nextest both feature sets, doc tests).
- [ ] **Step 3: Commit** `docs(box): name target, relayout and merge-entry on the prompt surfaces`.
- [ ] **Step 4:** Merge `feat/box-entries-across-branches` into `experiments` ff-only (rebase first if `experiments` moved), and release with `./scripts/rb.sh` only when Marius says so.
