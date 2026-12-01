---
id: '3c5fa35d9d2754a7'
kind: bug
status: mitigated
title: 'BUG: three tools::grep "outside a git repo" tests failed once in the gate''s default lane and passed on re-run'
tags:
- cluster/unclassified
closed: 2026-11-17
last_observed: 2026-11-16
opened: 2026-09-24
owner: marius
reopen_trigger: 'Any of a_gitignore_outside_a_git_repo_is_not_applied, include_hidden_suppresses_the_warning_even_on_a_zero or widening_outside_a_git_repo_stays_bare fails again in tools::grep; triage per § Zombie 2026-11-02 (named ancestor = environment fault; bare left: 0 right: 1 = premise held, check CWD-changing tests).'
severity: medium
unverified: STANDING The creator of the empty `.git` directories in /tmp and ~/.cache/cc-tmp is unknown, so the hazard still exists for targeted runs through with-slot.sh and for any tool that uses those roots.
---

# BUG: three `tools::grep` "outside a git repo" tests failed once in the gate's default lane and passed on re-run

## Summary

In one `./scripts/gate.sh` run, three `tools::grep` tests failed in the default lane. They had passed in the same run's lean lane minutes earlier, and they passed on an immediate re-run. The failing assertion says a `.gitignore` was honoured in a tempdir with no `.git` above it. The cause is unknown. It is recorded now so the next occurrence can be matched against it, instead of being re-read as a regression in whatever diff is under test.


### Re-checked 2026-10-08 — no reproduction in twenty targeted default-feature runs

Ran all three named tests together, twenty times, using `CODESCOUT_SKIP_ONNX_TESTS=1 scripts/with-slot.sh` and `cargo test --lib -- <three full test names>`. Read every repetition's result and all three named verdicts: **20 completed runs, each 3 passed and 0 failed**, final command exit 0. These are 60 successful test invocations in total, not 60 full-suite runs. All three tests also passed in today's full lean and full default-feature runs. This establishes no recurrence in those two full-suite executions, not a root cause or a fix; the gate's overall verdict is reported separately.

Re-read all three fixtures, `rooted_ctx`, `Grep::call`, `WalkAudit::git_ignore_in_effect`, and the two CWD-changing tests named by the record. The grep fixtures supply absolute tempdir paths. The warning predicate walks those absolute paths' ancestors. The current `ignore` dependency's repository discovery also walks the search path's canonical ancestors for `.git` or `.jj`. None of this establishes CWD mutation as the original cause; it remains an unproven candidate. A grouped rerun excludes most of the other tests and cannot settle a suite-wide race.

Keep open for diagnosis rather than claim fixed. On recurrence, capture each tempdir and its ancestor markers at the failure, the warning clause actually emitted, and concurrent CWD-changing tests. No production fix or regression test was added.


Gate fallback completed with `FMT=0 CLIPPY=0 LEAN=0 DEFAULT=101`. The default lane's failures were exclusively `codescout-embed`'s two real-weight ONNX tests, both reporting missing `CODESCOUT_TEST_ONNX_DIR`; the fallback had omitted gate.sh's `CODESCOUT_SKIP_ONNX_TESTS=1` default. A focused `CODESCOUT_SKIP_ONNX_TESTS=1 scripts/with-slot.sh cargo test -p codescout-embed --features local-embed` rerun exited 0. This is fixture setup, not recurrence of the grep flake, and the opt-out does not validate actual ONNX vectors.

### Implementation gate re-check 2026-10-08

The subsequent implementation gate completed with `PYTHON_LIGHT=0 FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0`. The outside-repository grep cases did not recur. No grep production change was made and this remains open; the root-cause hypotheses above are still unproven.


### Measured 2026-10-16 — a `.git` above the tempdir reproduces the exact failure

I ran the three tests with the pre-change binary and `TMPDIR` pointed at a directory under a throwaway `git init` repo. All three failed with `left: 0 right: 1` and the same assertion text as the 2026-09-24 log. The control run, with the normal `TMPDIR`, passed. So a `.git` in any ancestor of the tempdir is **sufficient** to cause this failure. That does not show it caused the 2026-09-24 failure.

**Ruled out:** no test sets `TMPDIR`. Only two comments mention it: `src/server.rs:14897` and `src/tools/run_command/tests.rs:1243`.

**Checked clean:** the `git init` sites in `src/agent/mod.rs` (`activate_populates_head_sha`, which uses `.current_dir(dir.path())`) and in `src/librarian/tools/mv.rs` (which uses `-C <tmp>`).

**Audited in a second pass, same day:** 24 Rust init sites in 14 files. The search pattern was `Repository::init`, `Repository::init_opts`, `.arg("init")`, `.args(["init"` and `["init"`. An earlier note said "about 34" sites. That figure came from a looser search, and I could not reproduce it. Every one of the 24 targets its own `tempfile::tempdir()`, or a child of one, through `-C <tmp>`, `.current_dir(<tmp>)` or a path joined onto a tempdir.
- `doctor.rs` joins `ROUTE_ROOT_NAMES` onto a tempdir. All six names are relative, so `Path::join` cannot replace the base.
- `retrieval/index_state.rs:393` calls `Repository::open(root)` first, which does not search parent directories. It falls back to `init(root)`, and `root` is a tempdir.
- `rekey.rs:1869` writes a `.git` file inside its own tempdir. That cannot reach a sibling tempdir.

The shell suites under `tests/` build their repos under `mktemp -d`. I read the two unscoped `git init -q .` calls (`tests/hooks-discrimination.sh:102` and `tests/count-with-members.sh:56`). Each follows `cd "$T" || exit 1` or `cd "$REPO" || exit 1`. `tests/gate-slot.sh:311` inits `"$WORK/repo"`. The search over shell and Python files returned 110 matches. I read 80 of them, so about 30 are not read.

**Result:** no Rust test in this repository can plant a `.git` in an ancestor of a grep tempdir.

**The ancestor chain depends on the launcher.** `TMPDIR` in the session that ran this audit was `/home/marius/.cache/cc-tmp`, not `/tmp`. Tempdirs made from that shell have the ancestors `~/.cache`, `~`, `/home` and `/`. None held a `.git` on 2026-10-16. A transient `.git` at any of them, or in `/tmp` when `TMPDIR` is unset, would reproduce the failure. That is a candidate, not a finding: nothing shows that one existed on 2026-09-24, and the 2026-09-24 gate's `TMPDIR` is unknown.

**Stale references corrected:** the `set_current_dir` lines cited under "Root cause" had moved. The sites are now `src/util/path_security.rs:2861` (test `write_within_cwd_allowed_even_outside_project_root`) and `src/agent/mod.rs:3317` (test `new_with_relative_path_canonicalizes_home_root`). A third site, `tests/e2e/eval_common/report.rs:144`, is in a separate test binary.

**Diagnostic change, not a fix.** Commit `1e67e8a3` (patch-id `07ed8ad7153c101ba089dd9a97e98a159895c191`, from `git show 1e67e8a3 | git patch-id --stable`) adds `tempdir_with_no_git_above()` to `src/tools/grep.rs`. The three tests use it. When an ancestor holds a `.git`, it panics and names that ancestor and the tempdir. Evidence: `tools::grep::tests` 52 passed, 0 failed. With `TMPDIR` under a throwaway repo, each guarded test now fails with the named-ancestor message. A mutation of the helper from `.exists()` to `.is_dir()` failed only the new helper test. The gate gave `FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0 FMT_STATE=passed`. This does not find the creator of the 2026-09-24 `.git`, and `WalkAudit::git_ignore_in_effect` is unchanged.

### Stress, ancestor watch and a `.jj` gap, 2026-10-16 (second pass) — still no recurrence

**Full-suite run with a private `TMPDIR`.** `TMPDIR=<fresh empty dir> CODESCOUT_SKIP_ONNX_TESTS=1 scripts/with-slot.sh cargo test --lib` (pre-change binary plus the guard commit `1e67e8a3`): `6848 passed; 17 failed`, 701 s. All 54 `tools::grep` tests passed. After the run the private `TMPDIR` held **no `.git` and no `.jj`**: this single execution of the whole lib suite, including the two `set_current_dir` tests (one of which sets the CWD to exactly that directory, the tempdir's parent), planted no marker in the tempdir's parent. The 17 failures are not grep tests (`peer::*`, `lsp::client::tests::*`, `librarian::tools::context::tests::*`); their cause was not investigated, and they ran with a non-default `TMPDIR`.

**Ancestor watch.** A 50 ms poll loop for 25 minutes, during the run above and with about ten peer sessions live, checked `.git` and `.jj` in `/tmp`, `/home`, `~`, `~/.cache`, `~/.cache/cc-tmp`, `~/.cache/cc-tmp/claude-1000` and the private `TMPDIR`. It logged nothing. A 50 ms poll would miss a marker that lives for less than 50 ms; three separate tests failed on 2026-09-24, which suggests a marker present for longer than that, though the timing of those three tests was not recorded.

**Loop with the CWD-changing tests.** 40 consecutive runs of `tools::grep` together with `new_with_relative_path_canonicalizes_home_root`, `write_within_cwd_allowed_even_outside_project_root` and `activate_populates_head_sha`: 40 times `59 passed; 0 failed`.

**Read at the bytes, `ignore` 0.4.25 `src/dir.rs`.** `add_parents` (lines 225-229) and `add_child_path` (266-267) set `has_git` when the directory holds `.git` (file or directory) **or `.jj`**. `matched_ignore` gates `.gitignore`, `.git/info/exclude` and the global ignore file on `has_git`, but not `.ignore` files: an `.ignore` in a tempdir ancestor would hide a file without any `.git` at all. Nobody has found one; `/tmp` held none on 2026-09-24 (measured then) and none held one today.

**One real gap found, fixed.** `WalkAudit::git_ignore_in_effect` and the guard helper looked for `.git` only. A `.jj` directory turns gitignore on in the walk (the new test `a_jj_workspace_applies_gitignore_so_the_widened_zero_names_it` measured `total: 0` with the file ignored), yet the completeness warning stayed silent and the guard would not have named a `.jj` ancestor. Both now share `WalkAudit::nearest_vcs_marker_dir`. Red first: both new tests failed, the second with the bare zero and no warning. This is not shown to be the cause of the 2026-09-24 flake (no `.jj` exists on this machine and `jj` is not installed); it only closes a place where the same symptom could hide.

**State of the root cause.** Still unknown. Narrowed: every `git init` / `.git` writer in the Rust tests targets its own tempdir (audited twice); a full run plants nothing in the tempdir's parent; the CWD-changing tests do not reproduce it in a loop. What remains is a `.git` (or `.jj` / `.ignore`) created by a process outside this test binary, present for the minutes the default lane ran. The 2026-09-24 `/tmp` check may also have looked at the wrong directory: sessions under the Claude harness have `TMPDIR=~/.cache/cc-tmp`, whose ancestors are `~/.cache`, `~`, `/home`, `/`, not `/tmp`.

### Re-checked 2026-10-30 — no recurrence in 80 more runs, including 40 under CPU load

In a worktree off `experiments` (`0f8705532`), `scripts/with-slot.sh cargo test --lib -- tools::grep` (65 tests, the three named ones included): 40 sequential runs, then 40 more with 32 busy-loop processes pinning cores. Counted every `test result` line: 80 of 80 `ok. 65 passed; 0 failed`. The test module was extended by two tests the same day; none is affected. The failure did not recur, so no fix was guessed and no code was changed. The 2026-10-16 finding (an ancestor `.git` above the tempdir reproduces the exact failure) is still the only known mechanism. Left open.


### Re-checked 2026-10-31 — the unscoped `git init` sites outside the Rust tests target their own directory

Grep over `*.sh`, `*.py`, `*.mjs` and `*.js` for `git init`, `jj init` and a quoted `"init"` returned 61 matches in 37 files. The tool printed 50 and its `offset` pages by file, so the last 11 matches were not isolated. I read the setup of the sites that name no directory in the call:

- `tests/prepare-commit-msg-session-id.sh:51` follows `T="$(mktemp -d)"` and `cd "$T" || exit 1`.
- `tests/test_measure_join.py:261` and `:1009` pass `cwd=` of a temp repo directory.
- `tests/test_build_git_dirty.py:49` runs in a `TemporaryDirectory` repo.
- `tests/count-with-members.sh:56` and `tests/hooks-discrimination.sh:105` were read on 2026-10-16.

The rest use `git -C <dir>`, `cwd=<dir>` or a path argument. No site initialises `~`, `~/.cache`, `~/.cache/cc-tmp` or `/tmp`. This does not name the creator of the 2026-09-24 `.git`: it was not found, and the unread matches stay unread. No code changed. Left open until a recurrence gives a `TMPDIR` and an ancestor listing.

## Zombie 2026-11-02 — reopen trigger

Status is now `zombie`: not observed since 2026-09-24 (`last_observed`), root cause unconfirmed. This record counts 140 targeted runs without recurrence (20 on 2026-10-08, 40 on 2026-10-16, 80 on 2026-10-30), plus the full lean and default lanes noted above. Re-read at HEAD on 2026-11-02: `tempdir_with_no_git_above` (`src/tools/grep.rs:1638`) panics and names the ancestor and the tempdir when `WalkAudit::nearest_vcs_marker_dir` (`src/tools/grep.rs:1445`) finds a `.git` or `.jj` above the tempdir. The three named tests use it (`:2744`, `:2922`, `:3564`). A recurrence will therefore say which case it is.

**Reopen when** any of the three tests (`a_gitignore_outside_a_git_repo_is_not_applied`, `include_hidden_suppresses_the_warning_even_on_a_zero`, `widening_outside_a_git_repo_stays_bare`) fails again. Then follow § Resume:
- If the panic names an ancestor, it is an environment fault. Find out what created that `.git` or `.jj`, and when. Record `TMPDIR` for the gate run and `ls -a` of every ancestor of it, `.ignore` included.
- If the old `left: 0 right: 1` appears instead, the no-marker premise held and the cause is something else. Check whether a CWD-changing test ran at that moment. A `--test-threads=1` re-run that passes would point at parallelism.


## Recurrence 2026-11-16 — two empty `.git` directories in the temp roots broke about 50 tests, and the guard named the cause

**Observed.** A full `./scripts/gate.sh` on the branch `feat/tracker-migration` (merge commit `6ebe4091b`, library tests in the DEFAULT lane) exited 1 with about 50 failing library tests. The first gate on the previous tree (`e40bf7d61`, minutes earlier) was green on every lane. The guard added by `1e67e8a3` fired as designed: the failing grep test panicked with "this test needs a directory with no `.git` or `.jj` above it, but `/tmp` holds one (the tempdir is `/tmp/codescout-gate-tmp.MTkEkI/…`)". Per the reopen trigger above, a named ancestor means an environment fault, not a code regression.

**Cause, measured.** Two empty directories were present: `/tmp/.git` and `/home/marius/.cache/cc-tmp/.git`. Both had a modification time of 2026-11-16 10:38:54, 1 ms apart, so one process made both. Both were empty (`total 0`). The creator was not found. At that time several peer sessions were live, and one session had a subagent running cargo tests. Nothing proves which of them made the directories.

**Wider than grep.** The 2026-09-24 record named three `tools::grep` tests. This run failed far more, because many tests assume a temp directory outside any repository, or assert on the read door's refusal text. Failing groups: `tools::grep` (3), `tools::onboarding` (6), `librarian::read_door` (2 plus `read_door_site_table`), `librarian::tools::link_dir_tests` (6), `librarian::indexer` (2), `librarian::identity::{key_space,repo_name}` (2), `librarian::lifecycle::collection` (1), `librarian::tools::{artifact,event_create,link,reindex}` (8), `server::guide_hint_tests` (7), `librarian::current_project`, `librarian::catalog::{augmentation,dual_write}`, and `cli::trackers::tests::a_project_that_is_not_a_git_repository_exits_2`. Only the grep tests name the ancestor. The others fail with unrelated messages (for example "the git repository cannot be opened", or an unexpected `leaf.md`), so a reader cannot see the cause from them.

**Reproduced, then cleared.** With `/tmp/.git` removed, the `cli::trackers` test and `read_door::tests::with_no_root_to_name_a_spelling_through_any_link_is_refused` still failed under `scripts/with-slot.sh`, because that run's `TMPDIR` is `~/.cache/cc-tmp`. After removing `~/.cache/cc-tmp/.git` too, both passed. The directories were removed with `rmdir`, which refuses a non-empty directory. A second full gate was started after that.

**What this adds to the record.** The root cause is still the same class: a `.git` made by a process outside the test binary, in an ancestor of the temp root. New facts: it happens in BOTH `/tmp` and `$TMPDIR` at once; it is a directory, empty, not a repository; and the damage is a whole-suite red, not three tests.

**Open follow-ups (not done).**
- `scripts/gate.sh` should check the ancestors of every temp root it will use for `.git`/`.jj` before it starts a lane, and stop with one line naming the path. Today only three grep tests say it, minutes into a lane, and about 40 other failures hide it.
- The other tests that need "no git above" should use `tempdir_with_no_git_above()` or fail with the same message.
- Find the creator. Candidates not yet checked: a hook or script that runs `mkdir -p .git` in a temp root, or a test helper in another repository on this machine. A watcher on `/tmp` and `$TMPDIR` for `.git` creation (inotify) would name the process.


**Update 2026-11-16, later (L-E2 gate runs).** The pair came back at 11:03:06, 11:31:30, 11:45:24, 11:53:17 and 12:01:22 (always both dirs, always the same nanosecond, always empty). Two gate runs on `1c7801dc2` were red with the same ~50-test signature. A polling watcher (`ps` snapshot at first appearance) saw the 12:01:22 pair appear during the gate's compile phase, before any test process ran, beside unrelated `uv … mcpo … codescout start --diagnostic` launches that were 1 s old. Creators ruled out by experiment (the dirs absent before, still absent after): the Python light lane alone (3 m 14 s), `bundled/session_context.py`, `cargo fmt -- --check`, a trivial background `run_command` job and its wake hook, `tests/test-skill-call-legality.sh`, and the L-E2 skill test. The creator is still unknown. Workaround that made the gate green (`FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0`, run 3 on the same tree, the dirs present throughout): `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh`, which puts the nextest `TMPDIR` under `/dev/shm`, whose ancestors cannot hold a stray `.git`. This is a supported knob (`scripts/gate.sh:180`), not a fix: `scripts/with-slot.sh` still uses `TMPDIR=~/.cache/cc-tmp`. A gate preflight, or `/dev/shm` as the default base, would remove the hazard for the gate.

**Update 2026-11-16, evening (Plan E2 landing gate).** The pair came back again: `/tmp/.git` (a plain empty directory) and `~/.cache/cc-tmp/.git`, both with the mtime 16:21, while the E2 branch was being reviewed (several subagents ran `git`, `git clone` and scratch-repo probes under `/dev/shm` and `~/.cache/cc-tmp`). `./scripts/gate.sh` on `56dd96fe3` ended `LEAN=100 DEFAULT=100` with 41 distinct test names red, all of them tests that build a temp directory and expect no git repository above it (`current_project`, `identity::key_space`, `identity::repo_name`, `indexer`, `read_door`, `tools::link_dir_tests`, `tools::grep`, `tools::onboarding`, `server::guide_hint_tests`). The same tree under `CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh` ended `FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0` (nextest 10,809 and 10,904 passed). Still unknown: the creator. New fact: the 16:21 creation fell inside a window where subagents were running probes, so a probe that runs `git init` or `git clone` with a relative or unset target in a temp root is a candidate; no run was made to confirm it. `scripts/with-slot.sh` still sets `TMPDIR=~/.cache/cc-tmp`, so targeted runs need `TMPDIR=/dev/shm` until the hazard is removed.

## Symptom (Effect)

Gate run 2026-09-24 22:25:50 local, `FMT=0 CLIPPY=0 LEAN=0 DEFAULT=101`, `5812 passed; 3 failed`:

```
test tools::grep::tests::a_gitignore_outside_a_git_repo_is_not_applied ... FAILED
test tools::grep::tests::include_hidden_suppresses_the_warning_even_on_a_zero ... FAILED
test tools::grep::tests::widening_outside_a_git_repo_stays_bare ... FAILED

panicked at src/tools/grep.rs:2328:9:
assertion `left == right` failed: no .git here, so the .gitignore must not be honoured:
{"file_groups":[],"total":0,"files":0, … "completeness_warning":"this zero describes what was searched, not the pattern. Hidden paths were not searched, including .gitignore at the search root. …"}
  left: 0
 right: 1
```

## Reproduction

Not yet reproducible. The three tests passed on an immediate re-run with the same target dir (`cargo test --lib -- <the three names>`).

## Environment

Linux; per-session gate target `~/.cache/codescout-gate/ebf651ec…`; `experiments`; about 10 sessions live on the checkout, one of them running `tests/gate-slot.sh` tempdir suites in the same period.

## Root cause

Unknown.

**Checked and not it:** measured 2026-09-24 right after the failure, `/tmp` held no `.git`, `.gitignore` or `.ignore`, and `git -C /tmp rev-parse` reported not a repository.

**Candidates, not verified:**
- Process-global state shared by parallel tests in the same binary: two tests call `std::env::set_current_dir` (`src/util/path_security.rs:2861`, `src/agent/mod.rs:3317`; lines re-checked 2026-10-16).
- A transient `.git`/`.gitignore` in a tempdir ancestor created by another process.

Neither has been shown to reach these tests: they search absolute tempdir paths, and `WalkBuilder::require_git` discovery was not traced.

## Evidence

The gate log above, plus the re-run (3 passed, 0 failed). The lean lane of the same gate run passed all three.

## Hypotheses tried

- `/tmp` held a `.git` after the failure: no (measured 2026-09-24).
- A test sets `TMPDIR`: no (searched 2026-10-16).
- Two `git init` sites, `activate_populates_head_sha` and `mv.rs`: both scoped to their own tempdir, so not it.
- Recurrence in twenty targeted runs and two full gates (2026-10-08): none.

## Fix

Not fixed at the source: the process that creates the empty `.git` directories in `/tmp` and `~/.cache/cc-tmp` is still unknown. Commit `1e67e8a3` only makes the next occurrence of the grep tests self-diagnosing; the second pass (2026-10-16) widened that diagnosis and the completeness warning's gate to `.jj` (`WalkAudit::nearest_vcs_marker_dir` in `src/tools/grep.rs`).

Mitigated for the gate on 2026-11-17, by the two follow-ups the 2026-11-16 recurrence listed:

- `scripts/gate.sh` now defaults the test temp base to `/dev/shm` (`CODESCOUT_GATE_TMPFS_BASE`, default `/dev/shm` in place of `/tmp`), whose ancestors are `/dev` and `/`.
- `scripts/gate.sh` runs a preflight before any lane. It walks from the effective test temp dir (the private gate directory, else `$TMPDIR`, else `/tmp`) to `/` and stops with exit 2 and one line naming the directory that holds a `.git` or `.jj`. `CODESCOUT_GATE_TMP_PREFLIGHT=off` skips it. `tests/gate-slot.sh` (case F3) and the Python gate-runner fixture (`tests/test_python_runner.py`) turn it off for their own runs, because their temp dirs may lie below a marker on a machine that has the hazard.

Not done: finding the creator; the other tests that need "no git above" using `tempdir_with_no_git_above()`; and `scripts/with-slot.sh`, which still sets `TMPDIR=~/.cache/cc-tmp`, so a targeted run on a machine with the hazard needs `TMPDIR=/dev/shm`.

## Fix provenance

- **SHA:** `bbeb5d8b1` (`experiments`)
- **patch-id:** `0f711eabcf56db23e31afd602e09358d0154eaa4`
- **SHA:** `cc1e8f2f7` (`experiments`)
- **patch-id:** `c4e3777b5fcef40a551acfeae526b5d4c1f871a3`

## Tests added

`an_ancestor_git_is_named_whether_it_is_a_directory_or_a_worktree_link_file` in `src/tools/grep.rs` (commit `1e67e8a3`). It pins the helper that names the ancestor `.git`, for both a directory and a worktree link file. It is not a regression test for the flake itself.

Second pass 2026-10-16: `an_ancestor_jj_marker_is_named_like_a_git_one` and `a_jj_workspace_applies_gitignore_so_the_widened_zero_names_it`, both red before `WalkAudit::nearest_vcs_marker_dir` and green after. They cover the `.jj` gap, not the flake.

2026-11-17, for the gate preflight: case F3 of `tests/gate-slot.sh` (a `.git` above the temp dir exits 2 and names it; a `.jj` does the same; with the preflight off the same TMPDIR runs the lanes). Measured: the whole harness passes (481 passed, 0 failed), and `HEAD` before the change failed one stale assertion (it expected 5 cargo commands and the gate runs 6), which was corrected in the same commit. End to end: with `/tmp/.git` present, `./scripts/gate.sh` with no override printed `test temp files in /dev/shm/…` and ended `FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0` (11057 and 11155 tests passed) with the Python light lane at 1836 passed. Before the change, the same machine state gave 41 red tests.

## Workarounds

Re-run the three tests before reading your own diff when a gate reds on them.

## Resume

On recurrence, read the panic first. If it names an ancestor, the cause is an environment fault: find out what created that `.git`, and when. Also record `TMPDIR` for the gate run. If the old `left: 0 right: 1` appears instead, the premise held and the cause is something else, so also check whether a CWD-changing test ran at that moment (a `--test-threads=1` re-run that passes would point at parallelism).

The audit of this repository's own `git init` sites is done (see above). The cause, if it is an ancestor `.git`, is therefore not in the Rust tests: a full lib run with a private `TMPDIR` left it clean (2026-10-16). It may still be in the unread shell files or outside the repository. What is left without a recurrence:
- read the 30 unread shell and Python matches (the unscoped `git init` calls in `tests/*.sh` were read again 2026-10-16: each follows a `cd` into its own `mktemp -d`, or is `git -C <dir>`);
- look for a tool or a peer session that runs `git init` in `~`, `~/.cache`, `~/.cache/cc-tmp` or `/tmp`: a 25-minute poll found none, but the failure was one-off;
- on recurrence, record `TMPDIR` and `ls -a` of every ancestor of it, `.ignore` included.

## References

- `docs/issues/archive/2026-08-27-grep-zero-is-silent-for-gitignored-paths-and-include-hidden-does-not-reach-them.md`: where two of the tests were written
- `docs/issues/archive/2026-08-07-grep-zero-match-silent-about-hidden-skip.md`: the third

## Events

### note — 2026-11-17T16:53:13Z — unknown
<!-- event {"id":"01M7N6TJGYYJFH0NF1XA7WGETM","kind":"note","created_at_ms":1794934393374,"author":null,"parent":"01M7JDQX9QJBWE64QPP0XKZFYA"} -->

> 2026-11-17 (claude-plugins session): two measurements and one audit gap. (1) RECURRENCE, measured 2026-11-16: empty `.git` directories were present in `/tmp` and `~/.cache/cc-tmp`; they made `mktemp -d` test dirs resolve the wrong project root and failed about 8 shell suites in claude-plugins. `rmdir` fixed it; they came back at 12:01:22 the same day. By 2026-11-17 neither existed. Creator not identified. These two paths are exactly the ancestor chain this bug names for a tempdir under TMPDIR=/home/marius/.cache/cc-tmp (the chain of the 2026-10-16 audit). (2) AUDIT GAP: the 2026-10-16 audit searched `Repository::init`, `.arg("init")` and `["init"`. None of those finds `create_dir_all(<x>.join(".git"))`, which creates an EMPTY `.git` dir, the symptom seen here. A grep for that shape over codescout/src returned 76 matches in 24 files (agent/mod.rs, cli/write_lock.rs, librarian/{adapter,read_door,current_project,augmentation_sidecar}.rs, librarian/tools/{append_entry,augment,doc_ref,doctor,event_create,link,reindex,link_dir_tests,read_door_tests}.rs, tools/{config/tests,core/tests,run_command/tests,grep,onboarding}.rs, workspace.rs, and others). Only one was read (doctor.rs, test `a_row_under_a_known_workspace_root_is_scoped_out_but_still_counted`, base `std::env::temp_dir()`): it does NOT create a `.git`. The other sites are UNREAD: whether each base is a `tempfile::tempdir()` child, or can be `temp_dir()` itself, is not established. No site with a literal or relative `.git` path was found (0 matches for `create_dir_all(".git")` and `Path::new(..).join(".git")`). (3) claude-plugins has one such site: tests/test-cross-platform-hooks.sh:200 `mkdir -p "$sp/.git" ...`; its `$sp` was not read. Next step if this is pursued: for each of the 76 sites, read the definition of the base variable; or run a persistent inotify watch on /tmp and ~/.cache/cc-tmp and log the time of the next `.git` creation to correlate with process starts.

### note — 2026-11-17T16:54:34Z — unknown
<!-- event {"id":"01M7N6X26TKYV6CVNFCMM9971C","kind":"note","created_at_ms":1794934474970,"author":null,"parent":"01M7N6TJGYYJFH0NF1XA7WGETM"} -->

> 2026-11-17 follow-up to the note above: inventory of the `create_dir_all(<x>.join(".git"))` sites in codescout src/tests/crates. A script resolved each site's base variable one hop (the nearest earlier `let <var> =`). Result: 76 sites. All resolved bases derive from `tempfile::tempdir()` (`tmp.path()`, `base.path()`, `dir.path()`, `canon(t.path())`) or a join onto one; none creates a `.git` in TMPDIR, /tmp or `std::env::temp_dir()` itself. Six helper sites did not resolve (augment.rs:1337, doctor.rs:23401, link_dir_tests.rs:1701, read_door_tests.rs:68, reindex.rs:3402, run_command/tests.rs:9446): their files contain no `temp_dir()`, `"/tmp"` or `TMPDIR` as a value (read_door.rs has only comments and the symlink test; doctor.rs uses `temp_dir()`/"/tmp" only as strings for validation calls and I read one such test, 18462-18520, which writes nothing). Also not resolved: the definition of `base` itself at cite_text.rs:459, doc_ref.rs:199, read_door.rs `base.join(...)` and append_entry.rs:2419 (`base` was not followed). The claude-plugins site tests/test-cross-platform-hooks.sh:200 creates `.git` under `$(mktemp -d)`. CONCLUSION: this does not support the Rust test fixtures as the creator of a `.git` in /tmp or ~/.cache/cc-tmp. It does not exclude them (see the unresolved list), and it does not cover other repos or processes. Candidate remaining: any process that creates a bare `.git` directory directly in TMPDIR or /tmp, run by a tool outside these two repos. Next step that would settle it: an inotify watch on /tmp and ~/.cache/cc-tmp logging the time of the next creation, to match against process starts.
