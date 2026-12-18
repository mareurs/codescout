---
kind: entry
status: wontfix
title: eight lib tests fail when the suite runs on cores oversubscribed 16 to 1, each through a wall-clock window or a subprocess deadline
closed: 2026-12-18
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-18 open -> wontfix codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-18
unverified: 'The migrate fix and the seven attribution test fixes are measured. The mutation check for a missing env detects six of the seven attribution tests. For the many-dirty-files test I measured a different mutant: a 1 ms scan timeout makes the hardened test fail 2 of 2. I did not run the missing-env mutant against it, and the old test was not run against the timeout mutant. The LSP test: 1 failure in 3 loaded runs before the change, 0 in 28 after, but the before sample is three runs, the cause of the slow request is unknown, and it is not shown that the new timeout branch ever ran. The scan floor rests on the assumption that history files are append-only; it was checked on one machine only, by the last 200 lines of each file. The history cache and the policy-loop change were shown equal to the old code on this machine''s corpus only, in one frozen run each (the harness sorts gaps, so it cannot see a change in gap order); the 374-gap difference between separate runs was attributed to drift but not traced. The timings were measured on a shared machine under load, one to a few runs each: the policy loop''s 22% is two runs per version. The Rust caller was run end to end once (18.5 s, one sample under load), not as a distribution. The new attribution columns have no data yet, and why hints stopped on 2026-10-20 is unknown. The whole gate was not rerun after rustfmt changed three files; the format check, usage:: and run_command::attribution were. normalize now compares path case exactly, which Windows Path.relative_to did not; Windows support of this engine is unproven. The peer''s sighting of four tests failing once at normal load was not re-checked. Commit 421b0f896 used --no-verify on the user''s approval after a hook flagged output.rs; its checks were run by hand. Join of 2026-11-14 (538 rows, 558 background jobs, 2026-11-07 to 2026-11-14): the slow and timed-out scans cluster where three or more heavy background jobs overlapped (76% of 25 rows above 15 s, against 15% of 344 rows with none and 18% of 169 with one or two), but that is a correlation on one machine and one project; foreground load leaves no record, a job counts as one however heavy, the job records carry a server pid and I did not map pids to sessions (so some counted jobs may belong to the scanning session itself), no scan was run without load, and six stale unfinished job records were left out.'
---

## Summary
One run of the whole `--lib` suite (`--no-default-features`) pinned to four cores with 64 `yes > /dev/null` loops on the same cores took 1600 s and failed 8 of 5394 tests. Each failure waits on a clock or a subprocess. This is an artificial load, far past a real gate lane, so it shows which tests have a wall-clock dependence, not that the gate is flaky at normal load. One run only; none of the 8 was re-run alone.

## Symptom (Effect)
The 8 failures and their first panic line:
- `lsp::client::tests::workspace_symbols_returns_project_symbols`, `src/lsp/client.rs:2390`: `LSP request timed out after 30s: workspace/symbol`.
- `migrate::sqlite_memory_vectors::hardening_tests::byte_identical_backup_replacement_is_refused_through_the_public_rebuild_call` (`sqlite_memory_vectors_hardening_tests.rs:547`), `empty_rebuild_still_rechecks_every_backup_byte_before_commit` (`:578`) and `same_inode_backup_corruption_is_caught_through_the_public_rebuild_call` (`:519`): `probe did not ...: Err(public rebuild did not reach the coordinated writer wait)`. In each, the rebuild itself returned `Ok`.
- `tools::run_command::attribution::tests::a_module_planted_beside_the_entry_does_not_run_through_the_shipped_path` (`attribution.rs:822`), `dir_trust::a_directory_swapped_in_after_first_use_is_not_run` (`:1208`), `a_red_naming_a_dirty_file_reaches_the_engine` (`:1558`) and `the_same_red_at_exit_zero_still_answers` (`:1606`): the python engine produced no hint (`got None`).

## Reproduction
`scripts/with-slot.sh bash lease-suite.sh 64 <out>` (session scratchpad of `f6c27cf1-225c-4791-9084-17cffa386faf`): build the lib tests, start 64 `taskset -c 60-63 yes` loops, run the test binary under `taskset -c 60-63`. The same session ran `lsp::manager::tests::a_silent_socket_that_appears_late_still_ends_the_connect_with_the_window` in that run and under 64 loops on two cores (15 of 15): it passed both times, so the peer's one sighting of it is not reproduced.

## Environment
Linux, `experiments` at `6ad4a5e4d` plus peers' uncommitted edits in the tree. A rust-analyzer started cold inside the run.

## Root cause

Migrate group (3 tests): confirmed. The probe samples the test thread's `/proc/self/task/<tid>/syscall` for a `clock_nanosleep` for at most 5 s. With a diagnostic added, one failing run showed 107 samples in 5 s: 105 `running` and two syscall 74 (`fsync`), never a sleep. The rebuild had not reached SQLite's busy wait; it was still doing its own work, starved of CPU. So the 5 s deadline measured the load.

LSP test: reproduced, cause of the slow request not confirmed. Alone it passed 4 of 4 under the load that failed it in the suite. Run with the whole `lsp::client::tests::` module (all rust-analyzer tests in parallel) under 64 busy loops on cores 60 to 63, it failed 1 run in 3: `called Result::unwrap() on an Err value: LSP request timed out after 30s: workspace/symbol`, the run took 51 s against 17 to 20 s for the passing runs. The test retried only on an empty answer, so a timed-out request went through `.unwrap()`. Why one request passes the 30 s ceiling is not known.

Attribution group (4 tests): confirmed, and it is a product limit as well as a test one. The shipped path `wip_author_diagnostic` spawns `python3 -I bundled/attribute-red.py`, which scans every transcript under `$HOME/.claude*` and `$HOME/.codex*` (`discover_claude_histories`, `discover_codex_histories`), with a ceiling of `ATTRIBUTION_TIMEOUT_DEFAULT` = 30 s. Timed alone on a small dirty fixture repo on 2026-10-31, with no load from me but on a machine shared with peers: 16.1 s, 20.7 s, 25.5 s (three runs, exit 0, 470 bytes out each). So a quiet call already uses 54 to 85% of the ceiling; any load pushes the scan past 30 s, the timeout returns `None`, and the test asserts "python3 is present but the engine produced no hint". That also explains the quiet-run failure of `the_same_red_at_exit_zero_still_answers`. The module comment recorded 5.0 s then 7.0 s in six days; it is 16 to 25 s now. The tests scan the real corpus of whoever runs them, so they depend on the size of that machine's history.

Correction, measured 2026-11-01: the 16 to 25 s was my fixture repo, which has no Claude history of its own. On the real checkout the old engine took 168 to 203 s per call on five sets of real dirty paths, so the 30 s ceiling cut it every time and the hint was silent. A profile of the fixture run: 14.5 of 17.3 s in `read_codex_history` over 387 Codex files (1.04 GB, 547,579 `json.loads` calls). Only 251 of those files (840 MB) mention this checkout's path, so a filter on the path would have cut about 20%.

Product effect, not yet measured in use: on this machine the red-attribution hint is silently absent whenever the scan exceeds 30 s. The code treats a timeout as silence by design (`_ => return None`).

## Evidence
`suite-load.txt` in that scratchpad: `5386 passed; 8 failed; 12 ignored; finished in 1600.35s`. Not checked: whether any of the 8 fails alone, whether the attribution failures are the python engine's own timeout or something else, and whether the tree's uncommitted edits play a part.

## Hypotheses tried
None.

## Fix

Migrate group: fixed. The probe's deadline is 60 s instead of 5 s, and its failure message carries the syscall counts it saw. No assertion changed. Under the same load, 4 of 4 runs of each of the three pass (12 of 12; 12 of 12 failed before).

- Fix SHA (on `experiments`): `0e59c5cd19af0d2e4ea8c7d91451b1b7a0c0e11e`
- patch-id: `393bd5aea1ffe752a18612582ca7e59dee85ef42`

Attribution group, the four tests listed under Symptom: fixed in the test code only. `AttributionEnv` has a new field, `engine_env`, a list of variables set on the engine child. It is empty on the shipped path. A test helper, `no_history`, points `FILE_PROVENANCE_ROOTS` at an empty directory and `FILE_PROVENANCE_CODEX_ROOTS_JSON` at `[]`. The engine then takes about 0.12 s and prints the same 470 bytes. Each of the four tests alone, 64 busy loops on 2 cores: before the fix 4 of 4 runs failed for each test. After the fix 16 of 16 loaded runs and 4 of 4 quiet runs pass. With the `.envs(...)` line removed, 0 of 16 loaded runs pass and 4 of 4 quiet runs pass. Gate: `./scripts/gate.sh` in a clean worktree at `304a66a55` with only this diff, every lane exit 0. A gate in the shared tree was red in other sessions' unfinished files.

- Fix SHA (on `experiments`): `b33315316110f787b58cb88997ed3e3bf13939a5`
- patch-id: `3449c12dd208615c1fcb7a069a59b015c0be17c9`

Three tests in `src/tools/run_command/tests.rs`: fixed in the test code and one signature. `handle_successful_output_with` has a tenth parameter, `attribution: Option<&AttributionEnv>`. `None` is the shipped path and calls the same `wip_author_diagnostic` as before. `Some(env)` calls `wip_author_diagnostic_with`. The three tests, `a_red_attaches_wip_authors_on_the_main_arm`, `a_red_attaches_wip_authors_on_the_buffer_only_arm` and `a_red_naming_many_dirty_files_carries_a_bounded_wip_authors`, run the engine over an empty history in the precheck and in the call under test. `no_history` moved to module level under `#[cfg(test)]`, so `tests.rs` shares it. Each test alone, 64 busy loops on 2 cores: fixed, 12 of 12 loaded runs and 3 of 3 quiet runs pass. With the `Some(env)` arm calling the shipped function, the main-arm and buffer-only tests pass 0 of 4 loaded runs each. The many-dirty-files test passes 4 of 4 either way, because it turns a missing diagnostic into a green skip: against the mutant it printed `skipping: no diagnostic at 3 files` and passed in 32.7 s (one run). On the fixed build it skipped 0 of 4 loaded runs, each 24 to 32 s. Gate: `./scripts/gate.sh` in a clean worktree at `8a12d9920` with only this diff, every lane exit 0.

The commit hook refused the commit twice. It named `output.rs` as written by another session, `f6c27cf1-225c-4791-9084-17cffa386faf`, which is the older id of this conversation. The staged diff of the file was byte-identical to my diff of it in the worktree (45 lines), no peer commit touched it since my base, and the file was clean before I applied the patch. I committed with `--no-verify` on the user's explicit approval, after `rustfmt --check` on the four files. A question to the other session was held, not delivered.

- Fix SHA (on `experiments`): `421b0f896cd5facc527453fc2304796977677690`
- patch-id: `6c0483bc99a64b23305f96606bcaaa662b9d2e55`

LSP test: the retry loop treats a request timeout as "not ready yet", like an empty answer. A third timeout fails the test, and any other error fails it at once with its text. 28 of 28 loaded runs of the module passed (8, then 20), where 1 of 3 failed before. One of the 20 took 57 s, the same slowness as the failing run, and passed. The test prints nothing on a retry, so it is not shown that the new branch ran in that run. Gate: `./scripts/gate.sh` in a clean worktree at `d00107d9b` with only this diff, every lane exit 0.

- Fix SHA (on `experiments`): `56457a853`
- patch-id: `074c352b69bac3ea6f8155309d52eace357f39ce`

Many-dirty-files test hardened: `a_red_naming_many_dirty_files_carries_a_bounded_wip_authors` skips only when `python3` is absent. With `python3` present, a missing diagnostic at 3 files fails it with `python3 is present but the engine produced no diagnostic at 3 files`. `python3_present` is `pub(crate)` with a `#[cfg(test)]` re-export for `tests.rs`. 3 of 3 quiet runs pass. With a 1 ms scan timeout in `no_history()` it fails 2 of 2 with the new message; that mutation is reverted and absent from the commit. The old test against that mutant was not run. Gate: `./scripts/gate.sh` in a clean worktree at `cf76d04cd` with only this diff, every lane exit 0.

- Fix SHA (on `experiments`): `4bc4b0960`
- patch-id: `8d5ad2c56ea2e3d8c516bd5f3ae55c3af8ebe6c1`

Transcript scan (product limit), partly fixed: `scan_provenance`, `scan_with_evidence` and `scan` take an optional `modified_since`, and history files last written before it are not read. `attribute-red.py` passes the oldest last commit among the hit paths minus 24 h (`scan_floor`). An unreadable mtime keeps the file; a path with no commit, or a time that does not parse, means no cut. The assumption is that history files are append-only: on this machine none of 7656 files had a record in its last 200 lines newer than its mtime plus 2 s (596 had no timestamp there and were not judged). Old engine against new on five sets of real dirty paths in this checkout: outputs byte-identical in all five. Recently committed paths: 186 to 203 s before, 12.4 to 12.8 s after, inside the 30 s ceiling. A path committed earlier: 200 s before, 116 s after. A set with an untracked path: 168 s before, 189 s after. Three tests in `tests/test_harness_provenance.py`; flipping the mtime comparison and dropping a file with an unreadable mtime each fail them. Gate: `./scripts/gate.sh` in a clean worktree at `5411907f8` with only this diff, every lane exit 0.

- Fix SHA (on `experiments`): `14f512875`
- patch-id: `c9d9fc4e3c6b3fe5d5197f9bede19e00a1fa61b2`

Transcript scan, second and third changes (2026-11-01).

Hoist: `read_claude_history` called `path.resolve()` for every line, 1.9 million calls and 13 million `lstat` calls, about 95 of 378 profiled seconds over this checkout's real Claude history (1,973 files, 8.09 GB). The path is now resolved once per file. Old and new reader give an equal digest (the value in the block below) over 198 real files (861 MB, 24,722 operations, 6,452 gaps); 23.4 s before, 14.9 s after, one run each. A test counts `Path.resolve` calls and fails with the per-line call put back. Gate: clean worktree at `4b57ff115`, every lane exit 0.

```
47f43dcf5d873064
```

- Fix SHA (on `experiments`): `c72131fc9`
- patch-id: `028e04ad26781ff808f1d66756c692b92fe626ff`

Per-file cache: `bundled/history_cache.py` stores one pickle per history file and reuses it while the code digest, path, size and mtime_ns match. The file is `stat`ed before it is read. A result with an "unreadable source" gap is never stored. The directory (`$FILE_PROVENANCE_CACHE_DIR`, else `XDG_CACHE_HOME` or `~/.cache`, under `codescout/history-cache`) is used only when it is a real directory owned by the user with no group or other access; entries are opened without following links. Any error falls back to reading the file. Each file is stored as soon as it is read. Embedded as the seventh engine script. 11 tests in `tests/test_history_cache.py`; four mutants each fail one (ignored header, caching unreadable results, no privacy check, following symlinks). Gate: clean worktree at `c72131fc9`, every lane exit 0, Python 1423 passed.

Equivalence on the real corpus, frozen to files untouched for 15 minutes: in one process, warm, uncached, warm, uncached gave one digest (the value in the block below, 90,917 gaps); a per-file check found all 2,355 files equal between the reader and the cache. An earlier three-run comparison differed by 374 gaps between the cold and warm runs. The per-file check and the later four-run order test show the cache is not the cause; the cause of that drift between separate runs was not pinned (the policy loop reads the live filesystem, and worktrees came and went; not verified).

```
6ff5fe9bda2f95cc
```

Speed through the real entry point (`attribute-red.py`, an untracked path so no floor, `timeout 30` as the Rust caller stops it, cold cache): calls 1 to 4 were killed at 30 s with 821, 1,347, 1,829 and 2,074 cache entries; call 5 answered, in 29.2 s. With the cache full: 16.4, 22.9 and 17.7 s, identical 534-byte output, under a machine load of 18 to 32.

- Fix SHA (on `experiments`): `e8b9935c4`
- patch-id: `eec808468c70c0da134994c569269b18e45cd2a6`

Policy loop (2026-11-01, design `docs/superpowers/specs/2026-11-01-policy-loop-speedup-design.md`): three changes in `bundled/file-provenance.py`, output kept identical for every caller (the red hint, the `file-provenance.py` CLI that `fmt-mine.sh` and the pre-edit hook run, tests). `normalize` tests the resolved path against the root as strings, with a separator in the prefix, instead of `Path.relative_to` (5.8 of its 10.8 profiled seconds). `scan_provenance` reuses `normalize` results within ONE call (27,707 of 76,207 calls had distinct arguments); the memo is local, so a second scan sees a retargeted symlink. `write_targets` returns at once for a tool name it has no branch for (`_TARGET_NAMES`, not named `*_TOOLS` because the Rust drift gate reads such a constant as a list of registered tools). Proof on the real corpus, files untouched for 15 minutes, old and new engine in ONE process, old, new, old, new: one digest on all four (the value in the block below, 90,808 gaps); `scan_provenance` took 17.9 and 16.1 s old, 14.0 and 12.6 s new, a mean saving of 22% (two runs each, shared machine; the design estimated 25 to 30%). 12 tests in `tests/test_policy_loop_speedup.py`; mutants (separator-less prefix, a memo that outlives the call, `run_command` missing from the set) each fail a test. A fresh Opus review of the commit found no Critical or Important issue; its test-blind-spot finding, re-graded Important, is fixed in `09c63ee15` (an AST walk replaces a regex, with a test that injects a forgotten branch). Gate: clean worktree at `0c2212674`, every lane exit 0, Python 1449 passed, the drift gate ok in both lanes.

```
67c7462ab5cbc348
```

- Fix SHA (on `experiments`): `88f77aeae`, test fix `09c63ee15`
- patch-id: `c6c17e8042d7c4e1f33d9e07119ca8e78eefab00`, test fix `6d5dc2713d7b972f9180b23a689b6474002694f1`

Attribution outcome (2026-11-01, design `docs/superpowers/specs/2026-11-01-attribution-outcome-in-usage-db-design.md`): a timed-out scan is silent in the response, so `usage.db` could not tell it from a red that named no dirty file. Read from `usage.db` (`run_command` rows, parsed from the `output_json` text): 16 hinted runs on 2026-10-20 and none on any day since, against 138 red runs with a diagnostic text from 10-21 to 11-01 (163 from 10-17 to 10-20, of which 44 hinted). The count of red runs uses `-->` and `panicked at` as a stand-in for the engine's own prefilter. No hint also held from 10-07 to 10-16. The data cannot say why. Two columns now record what the engine did: `attribution_outcome` (`hinted`, `silent`, `timed_out`, `tooling_failure`, `spawn_failed`; NULL when the engine did not start) and `attribution_ms`. A timeout also writes one log line. The response is unchanged, and a test pins that. Fourteen new tests; four mutants (drop the `timed_out` record, swap `hinted` and `silent`, answer a timeout with text, make the response depend on the sink) each fail a test. Gate in a clean worktree: Python 1454 passed, the clippy, lean and default lanes exit 0. The format lane refused in the fresh worktree (no write record there, so ownership was UNKNOWN). My three files were then formatted with `rustfmt` after I checked that every changed line was mine, and rechecked: `fmt-mine --check` exit 0, `usage::` 108 passed, `run_command::attribution` 40 passed. The whole gate was not rerun on the formatted bytes.

- Fix SHA (on `experiments`): `498b84bc4`
- patch-id: `2f20e37799b706c4475147b5ddd883c92079a369`

A fresh Opus review of that commit found no Critical issue and two Important ones, both fixed in `8cbbdb2d6`: (1) NULL does not mean "a red with no diagnostic text": stage 0 skips only exit 0 with nothing failure-shaped, so any non-zero exit starts the engine and a failed `ls` or a `grep` with no match records `silent` (live row 247866); the docs, the design and the plan were corrected and a test pins it; (2) the engine's own exit-0 notice "red attribution is unavailable" was filed as `hinted` and is now `tooling_failure`, through a prefix shared by `engine_outcome` and `finished_outcome` and a drift test against `bundled/attribute-red.py`. Three new tests, three mutants each killed by the test written for it. The gate was run again in a clean worktree: Python 1454 passed, all four lanes exit 0. The review confirmed that `record` runs inside the sink's scope in production, and the live `usage.db` holds two such rows (`silent` 145 ms, `hinted` 6,839 ms). Deferred Minors: the clock includes the stdin write, the wait-error branch has no test, and the `spawn_failed` arms write no log line.

- Review fix SHA (on `experiments`): `8cbbdb2d6`
- patch-id: `2e14969bcd8139cf7a990e2222682febb9e00a58`

Not fixed:

- The warm engine: `scan_provenance` alone is now about 13 s on the real corpus (was 17 s); measured on 2026-11-01 with phase timers: 12.8 to 13.1 s warm, of which shell-command `write_targets` is 5.81 s (`run_command` 4.04, `Bash` 1.77), `normalize` 1.45, `merge_history_batches` 0.61, and about 4 s is unpickling, sorting and loop overhead that no timer claims. The whole `attribute-red.py` call, warm, at a load average of 40 on 64 cores: 2.8 to 5.4 s for a file with a commit floor, 13.5 to 14.7 s for an untracked file (no floor). Under heavier load it can still pass the 30 s ceiling, and the hint is then silent. What remains in the loop: the shell-command regexes in `write_targets` (about 105,000 calls, 42% of the 249,056), and the `capable` and `write_base` work per operation. The deferred approach 2 (store each operation's targets in the cache entry) would remove the regexes; it needs the cache digest to cover `file-provenance.py` and keeps doc-tool targets dynamic.
- Through the Rust caller there is one sample: a red naming the untracked `bt.txt` on binary `a3c21e540` (it contains `e8b9935c4` and `88f77aeae`) returned the hint in 18.5 s (`usage.db` row 247141), about 4 s more than the standalone call. A distribution needs the new columns to fill.

## Tests added

No new test. The fix changes four existing tests so they scan an empty history. The mutation check above shows that they detect a missing `.envs(...)` line: 0 of 16 loaded runs pass without it.

The three tests in `tests.rs`: the mutation check detects a missing env for two of them (0 of 4 loaded runs pass each). It cannot for the many-dirty-files test, which skips instead of failing. Its evidence is the skip count under Fix: 0 of 4 on the fixed build, a skip against the mutant.

## Workarounds

The attribution tests have a fix in their own code. Before it, at a normal gate load these were not seen to fail, except the sightings below.

- Two sightings are recorded in `78f30eb614d3fba3`.
- A peer session (`codescout-5f`) reported that four attribution-family tests in `run_command` failed once in a gate at normal load (lib lane 696 s) and passed alone and in the next two gates: `dir_trust::a_directory_swapped_in_after_first_use_is_not_run` and the three tests in `src/tools/run_command/tests.rs` listed under Fix. I did not re-check that report. It contradicts the earlier statement that these were not seen at normal load.

## Resume

State on 2026-11-02: migrate group fixed, seven attribution tests fixed, the rest open. CI on `experiments` run `41413376172` (`c3339b9f5`) finished with `success`, every job; the two runs before it, on `32b3df112` and `a298f673d`, failed. Four attribution tests had failed on all three Windows jobs in the `a298f673d` run (three of them already before the 2026-11-01 commits, plus the new `an_engine_that_answers_records_hinted`); they pass in the green run as part of its all-jobs success. I did not read the fix for them, which another session made.

Open:

- `lsp::client::tests::workspace_symbols_returns_project_symbols`: tolerant of a timeout since `56457a853`. The retry rules now run in four unit tests that need no language server, and the test prints the timeout count (`6d2e402be`). Measured on 2026-11-01 with 64 busy loops and the test both pinned to cores 0 to 3: the first run hit the ceiling. Eleven requests answered empty in 0.3 ms to 274 ms, the twelfth took 30.0 s and timed out, and the thirteenth answered with the symbol after 4.1 s. So one request waits while rust-analyzer is not ready, and the server answers soon after the client cancels it. One run, not a distribution. Not established: what rust-analyzer was doing during the 30 s (no server log or progress notification was captured), so "it was still loading the workspace" is a reading of the timings, not a finding. The tolerance of two timeouts matches what was seen, and the cancel-and-retry answered within 4.1 s. Second sighting, 2026-11-02, on `windows-latest` (CI run 41438665030, tip `134c8be59`): the test failed with "workspace/symbol 'add' should return results within the retry budget" after 61.39 s, the whole 120-attempt Windows budget. The line that reports timed-out requests was absent from the stderr, so every request answered empty and none timed out: a different shape from the 30 s timeout above. The runner was loaded (three `migrate` tests passed after more than 120 s). No commit between the green run 41431890153 and this run touched `src/lsp`. Rerunning only that job on the same commit passed. So it is intermittent. Not established: why rust-analyzer did not index within 60 s in the failed attempt.
- The product limit, remainder: the warm engine is about 13 s in `scan_provenance` plus unpickling and git, against the 30 s ceiling, so the margin is still modest under load; the cold fill takes about five 30 s calls. Options, none chosen: approach 2 of the design (targets stored in the cache entry); a lean path for the red hint only, which must not touch the CLI ([[bug-fix-session-log:F-206]] in `bug-fix-session-log`: the CLI uses records older than the floor); raising `ATTRIBUTION_TIMEOUT_DEFAULT`. Done since: one end-to-end run through the Rust caller (18.5 s, see Fix). Not done: a distribution of attribution times and outcomes (read it from `usage.db` once the new columns have data: `select substr(called_at,1,10) d, attribution_outcome, count(*), max(attribution_ms) from tool_calls where attribution_outcome is not null group by 1,2`). First read, 2026-11-02, a few hours after the binary shipped: 2026-11-01 `hinted` 6 rows (longest 7,669 ms, one of them my own live check) and `silent` 92 rows (longest 5,389 ms); no `timed_out`, `tooling_failure` or `spawn_failed` row. Too short and unloaded to choose between the options; read it again after a few days. Second read, 2026-11-02 (same query): 2026-11-01 `hinted` 6 rows (longest 7,669 ms) and `silent` 103 rows (longest 5,389 ms); 2026-11-02 `silent` 50 rows (longest 223 ms), no `hinted` row. Still no `timed_out`, `tooling_failure` or `spawn_failed` row, in 159 rows over two days; the six `hinted` rows include my own probes. That is a read of two days and one machine, not a distribution, so it does not choose an option. Done on 2026-11-01: the stale "~7 s" comments in `attribution.rs` (`f03af0282`) and the companion hook's "~7s" text for the CLI, which now says about 20 s after a timed run of 19.4 s (plugin repo `4f93e80`).
- The commit hook named a stale writer for `output.rs` (see Fix). Filed as `581b05bbe41134f3`.
- Why no red run has carried a hint since 2026-10-20: unknown. Candidates: a timeout (the engine without the cache decoded everything in about 240 s, and the cache shipped on 2026-11-01; I did not check which engine each earlier binary embedded), or reds that name no dirty file. The new columns will separate them.

## Remaining items, 2026-11-03

State on 2026-11-03: the three items left open under Resume were triaged. None is fixed. Status stays `open`.

1. **The 30 s attribution ceiling: the higher `ATTRIBUTION_TIMEOUT_DEFAULT` was examined and not taken.** Three reasons, each read at the bytes:
   - It removes none of the failures this record describes. Every test that asserts a hint now runs the engine over `no_history()` (`attribution.rs` tests and the two `Some(&env)` callers in `tests.rs`, lines 9923 to 9994; `a_red_naming_many_dirty_files_carries_a_bounded_wip_authors` at 4054). The default reaches no hint-asserting test, so a higher one changes no test result.
   - The record's own data shows no timeout. Third read of `usage.db`, 2026-11-03 (query under Resume): 2026-11-01 `hinted` 6 (longest 7,669 ms), `silent` 103 (5,389 ms); 2026-11-02 `hinted` 10 (8,942 ms), `silent` 85 (509 ms); 2026-11-03 `silent` 1 (182 ms). That is 205 rows and no `timed_out`, `tooling_failure` or `spawn_failed` row. The longest call took 8.9 s, 30% of the ceiling. One machine, one project, three days.
   - The scan blocks the red's response. `inner.rs:870` awaits `handle_successful_output_with`, which awaits the engine (`output.rs:1627` to `1633`) before the response is built. So the ceiling is the longest delay that a slow scan can add to a red. A higher ceiling makes the user wait longer for that red; it does not make the scan faster. Under the 16 to 1 load this record studies, a CPU-bound 13 s warm scan scales to about 16 x 13 = 210 s. That number is arithmetic from the load ratio, not a measurement. No ceiling a red response can afford covers it.

   If a fix is needed, the option I would pick is approach 2: store each operation's targets in the cache entry. The phase timers (Not fixed, above) give 5.81 s of the 12.8 to 13.1 s warm `scan_provenance` to shell-command `write_targets`, and approach 2 removes that work. The saving is estimated, not measured. Costs: the cache digest must cover `file-provenance.py`, so every edit to that file invalidates every entry (2,355 files here). A cold refill was measured at four calls killed at 30 s before the fifth answered. Doc-tool targets stay dynamic. Equivalence must be proved again on the real corpus.

   **Reopen trigger:** a `usage.db` row with `attribution_outcome = 'timed_out'`, or a `hinted` row above 15,000 ms (half the ceiling).

   **Trigger FIRED 2026-11-04 (fourth read, same query).** Row 258335, 2026-11-04 08:58:09, `hinted`, **19,917 ms** — sessionId `732f1c09-df3f-48d4-be63-d9326860edda`, a deliberate TDD red (`scripts/with-slot.sh cargo test --lib op_4_names_exactly_the_profiles_compile_writes_to`), so a real red on a loaded machine (a gate and an eval ran in the same hour), not a probe. Under the 30 s ceiling by 10 s. Distribution to date: 11-01 hinted 6 / silent 103 (max 7,669 / 5,389 ms); 11-02 hinted 10 / silent 85 (8,942 / 509); 11-03 hinted 2 / silent 37 (8,832 / 201); 11-04 hinted 1 / silent 44 (19,917 / 341). Still zero `timed_out`, `tooling_failure` or `spawn_failed` rows in 288. Hints did resume after the 10-21..11-01 gap. One row over the trigger is one row; the choice among the options above (approach 2, a lean red-only path, or a higher default) is the operator's and is now due.
2. **`lsp::client::tests::workspace_symbols_returns_project_symbols` on Windows CI** (CI run 41438665030, 2026-11-02): the cause is unknown, and it cannot be fixed now. The test failed one time on `windows-latest` with every request answered empty for 61.39 s, and passed when the job was rerun on the same commit. No log shows what rust-analyzer was doing. **Reopen trigger:** any new failure of this test after 2026-11-02, on any runner. At that point, capture rust-analyzer's own log and its `$/progress` notifications in the failing run before you change the retry budget.
3. **`usage.db` attribution distribution:** the third read is under item 1. Three days on one machine is not yet a distribution. **Reopen trigger:** read the query again on or after 2026-11-10, or sooner if item 1's trigger fires. Also on that read, check whether hints continue to appear, because the gap from 2026-10-21 to 2026-11-01 has no hint and no known cause.

**Item 1 FIXED 2026-11-04 by approach 2 ([[resume-context-injection-remaining-work:CIW-10]]), commits `c754e00b3` (patch-id `6619d1c4fc76594d4ee8a8d91e963b40d7bc19b6`) and `d8f3512c8` (patch-id `3e8cf889a3c2b0c5de7c7190cb5bac2f5a38d7fc`).** Spec `docs/superpowers/specs/2026-11-04-attribution-write-targets-in-cache-design.md`, plan `docs/superpowers/plans/2026-11-04-attribution-write-targets-in-cache.md`. The pure part of `write_targets` moved to `bundled/write_targets.py`; the history cache stores each operation's `static_targets` and the doc tool's catalog-id targets stay live.

- **Identity, measured.** One process, the real corpus (history files untouched for 15 minutes), old (`9e1185077`) then new then old then new, each with its own fresh cache: four equal digests, `487b08d8805725feece45be8f80f0252de04418986c3381b2f504e24752b6bbe` (10,502 owner paths, 96,673 gaps; list order kept, only dict keys and sets sorted).
- **Time, measured.** Lifetime scan, same run: old 122.7 s cold and 121.5 s warm; new 124.8 s cold and 8.9 s warm. On the `attribute-red.py --paths` path (floor-bounded), warm medians of three alternating runs: old 1.66 s, new 0.95 s, saving 42.8% against the 15% stop rule; identical stdout. The old warm scan stays near its cold time because the targets are recomputed on every scan.
- **Tests.** Seven new in `tests/test_write_targets_cache.py`, plus the golden table that pins the pre-move output; mutants (cache key without `write_targets.py`, loop ignoring the catalog part, catalog part first, catalog targets stored) each fail a test. Gate: `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0` (6,010 lean, 8,874 default).
- **Still open.** The first scan after deploy misses every entry once (cache key changed), and a cold refill is still about 120 s here, which exceeds the 30 s ceiling, so the first red after a deploy may carry no hint. Under heavy CPU load a warm scan can still be slow. The `timed_out` reopen trigger and items 2 and 3 stand.

**Fifth read, 2026-11-04 about 15:20 UTC (same query): the first `timed_out` row.** `usage.db` holds 337 attribution rows: 26 `hinted`, 310 `silent`, 1 `timed_out`, 0 `tooling_failure` or `spawn_failed`. The `timed_out` row is 261282, 2026-11-04 14:35:53 UTC, `run_command`, `attribution_ms` 30,012 and `latency_ms` 30,031: that red's response waited the whole ceiling and carried no hint. Its sessionId is `a05f4d3d-5f06-4f34-bb28-f0d5a1c973d1`, not the session of the earlier rows (the table stores no command text, so which red it was is not known). Three more `hinted` rows on 2026-11-04 took 11.2 to 11.5 s (10:18, 10:24 and 10:26 UTC), beside the 19.9 s one above. 2026-11-04 totals: `hinted` 8 (longest 19,917 ms), `silent` 84 (481 ms), `timed_out` 1.

The reopen condition this record gave for the ceiling, any `timed_out` row, has now fired once. What is not known: whether that session ran an engine with [[resume-context-injection-remaining-work:CIW-10]] (`c754e00b3` at 12:31 and `d8f3512c8` at 12:36 UTC; the engine script appears to be extracted from the binary, as the tests use an extraction directory, so it depends on whether that session's binary was rebuilt after them, which I did not check); what the machine load was at 14:35 UTC. It was not the load of the session that wrote this read: its busy-loop run started at 14:39:52 UTC, four minutes later. One row is one row. The choice among the options (a lean red-only path, a higher default, or leaving it) is still the operator's, and the scan still blocks the response, so a higher ceiling lengthens the wait and does not speed the scan.

## Read of usage.db, 2026-11-12 (item 3 date reached)

Same query on `/home/marius/work/claude/codescout/.codescout/usage.db`, read 2026-11-12. `timed_out` rows: 1 on 11-04 (30,012 ms), 2 on 11-11 (30,204 ms max) and 3 on 11-12 (30,003 ms max), 6 in all. `hinted` rows above 15,000 ms (the trigger from item 1) by day: 11-04 1, 11-05 1, 11-07 2, 11-08 5, 11-09 12, 11-10 1, 11-11 28, 11-12 30. Longest `hinted` per day: 11-09 29,859 ms, 11-11 27,642 ms, 11-12 28,438 ms. No `tooling_failure` or `spawn_failed` row. Hints did not stop: `hinted` rows exist on every day except 11-06.

So the reopen trigger is no longer a single row. On 11-11 and 11-12, 58 of 174 `hinted` rows took more than half the ceiling, and the longest took 94% of it. The table has no command text, no load figure and no binary id. So these rows do not show why the scan is slow on those days (a corpus that grew, a cold cache after a deploy, or machine load). Not checked: whether those rows came from one session or several, and whether their binaries held [[resume-context-injection-remaining-work:CIW-10]] (`c754e00b3`).

The choice among the options (a lean red-only path, a higher default, leaving it) is still the operator's. A higher default lengthens the wait of a red whose scan is already slow. Next read, to separate the causes: group the `hinted` rows above 15,000 ms and the `timed_out` rows by `session_id` and by hour, and compare with the load at those times.

## Decision of 2026-11-12: the ceiling is 60 s

The operator chose the higher ceiling, against the recommendation above to keep 30 s and read the slow rows by session and hour first. `ATTRIBUTION_TIMEOUT_DEFAULT` is now 60 s (`src/tools/run_command/attribution.rs`).

- Fix SHA (on `experiments`): `31d138b1a8ef797d735cfee7cf1df3bb22a2d259`
- patch-id: `f6297dfb5d5926be4764a22f4eaf8a74143c0d6f`

What it does: a scan that took 30 to 60 s now returns its hint, where it returned `timed_out` and no hint. The longest answered scan so far took 28.4 s, so 60 s is about twice that.

What it costs: the scan blocks the red's response, so a red whose scan is slow can now wait up to 60 s before the answer comes back. Nothing makes the scan faster, and the cause of the slow scans on 11-11 and 11-12 is still unknown.

Checked: `cargo test --lib --no-default-features tools::run_command::` passed (499 passed, 0 failed). No test pins the default value. Not checked: the default-feature suite, whether a 60 s response exceeds a client-side tool timeout, and the companion hook text, which says the scan takes about 20 s (plugin repo, not read here).

Still open: why the scans are slow, and a distribution after the change. Re-read the same query after a few days: `timed_out` rows should fall to zero if the ceiling was the only limit. A `hinted` row above 45,000 ms, or any `timed_out` row at the 60 s ceiling, reopens the choice of a lean red-only path.

## Read of usage.db by session and hour, 2026-11-12 (session `5f715d8f`)

Same table, read at 12:30 UTC with `sqlite3 -readonly`: rows with `attribution_outcome` `hinted` or `timed_out`, grouped by `coalesce(cc_session_id, session_id)` and by hour. This was the "next read" named in the section above. The time column is the time of recording, so a row's call started up to `attribution_ms` earlier.

- **Quiet floor.** Eight hours had a single scanning session. In seven of them (2026-11-11 07h, 08h, 11h, 17h, 18h; 2026-11-12 06h, 12h; one to four scans each) the average scan took 8.1 to 13.7 s. The eighth, 2026-11-12 10h, averaged 22.2 s over five scans (see "Not explained").
- **All three `timed_out` rows of 2026-11-12 fall inside a window in which I ran `burn.py`** (64 busy processes, one per core; the windows are the start time and length of my own `run_command` calls, read from this session's transcript): 08:18:21 and 08:21:38 inside 08:17:11 to 08:24:11, and 09:28:17 inside 09:26:03 to 09:32:43. All three belong to session `e4a747a2`. My first window was 08:11:50 to 08:16:30 and my fourth 12:23 to 12:28; the fourth produced no row. A further row inside a window is my own, 08:16:08, `hinted`, 24,565 ms. The load was mine, on the shared host, and the scans of other sessions ran under it. I did not run those scans without my load, so "my load caused the timeouts" is not shown, only that the timing is the same. The two `timed_out` rows of 2026-11-11 (22:08:19 and 22:12:05, also session `e4a747a2`) are not mine, but they also coincide with load: the background-job records show at least four `gate.sh` runs of other sessions overlapping them (22:05 to 22:13, 22:09 to 22:16, 22:09 to 22:18, 22:14 to 22:23) and docker builds, and this session's transcript holds no `burn.py` call that day. The `timed_out` row of 2026-11-04 is outside this session's transcript (it starts 2026-11-11 11:53), so I say nothing about it.
- **Not explained by my load.** From 09:36 to 09:58 session `e4a747a2` scanned at a steady 20.1 to 25.5 s (11 rows, no timeout); from 10:20 to 10:35 five rows of 21.1 to 25.2 s, in an hour with one scanning session. From 11h the scans are back near the floor: the 11h and 12h averages are 12.8 s and 10.9 s, the longest 15.8 s. Background-job records show gate runs in 09:14 to 09:32 (mine and a peer's) and 11:33 to 11:45, none that cover 09:36 to 10:35. The cause of that stretch is unknown.
- **Concentration.** Since 2026-11-11, session `e4a747a2` has 39 of the 63 rows above 15 s and 80 of 179 rows in all, with 49% slow; the other sessions with five rows or more are at 8 to 40% slow. Every one of them averages 11.8 to 16.3 s a scan, so the scan is slow in every session, not in one.
- **Effect on the decision above.** The 60 s decision was made on a read that counted six `timed_out` rows: three inside my load windows, two beside four concurrent gate runs of other sessions, and one (2026-11-04) that I did not check. So at least five of the six happened while the host ran a known heavy job. That does not reverse the decision. It lowers how much those rows say about the ceiling being the limit under normal use. A later read should leave out, or mark, the time of any deliberate load. The windows are recoverable: every `run_command` background job leaves a record with `started_at`, `finished_at` and `command` in `~/.cache/cc-tmp/codescout-bg/`. I read my four `burn.py` runs there and they match this session's transcript to the second. But nothing joins those records with `usage.db` rows, the rows carry no load figure, and a foreground command leaves no record.

Not checked: whether the scans of `e4a747a2` in those windows would have finished under 30 s without my load; machine load at any other time (the table holds no load figure); the load of sessions that run foreground commands, which leave no background-job record; whether the 20 s stretch is a cache refill after a script change (the cache key covers `write_targets.py`).

## Addendum, 2026-11-12 (session `5566e8a8`): a second load source in the 09:28 window

The `timed_out` row at 09:28:17 UTC (`usage.db` times are UTC: the newest row, 12:41:23, matched `date -u` at 12:41:28) lies inside the `burn.py` window above, 09:26:03 to 09:32:43. It also lies inside a run of mine: a loop of eight full lean test suites, `run-2.log` of that loop finished at 09:30:39 UTC (11:30:39 +0200, by file mtime) and `run-1.log` at 09:26:32. So two sessions loaded the host in that window, not one. My suites ran under no busy processes, so their load is smaller than `burn.py`'s; I did not measure either. The same loop's four earlier rename-test runs under 64 busy loops finished between 09:02 and 09:23 UTC and match no `timed_out` row.

This changes nothing in the section above. It adds that at least one of the six `timed_out` rows coincides with load that was not the author's of the read, so the rows say even less about the ceiling under normal use. The same limit holds: coincidence is not cause, and I did not re-run the scans without load.


## Join of usage.db rows with background-job records, 2026-11-14 (session `5f715d8f`)

This is the join that the section "Read of usage.db by session and hour" said did not exist. I ran it on 2026-11-14 and the script is not kept in the repository (it lives in this session's scratchpad), so the method is stated here.

**Method.** Rows: `usage.db` rows with `attribution_outcome` `hinted` or `timed_out` from 2026-11-07 15:47 UTC, the first background-job record, to 2026-11-14 17:27 UTC. That is 538 rows. A row's window is `[called_at - latency_ms, called_at]`. Jobs: the records in `~/.cache/cc-tmp/codescout-bg/` that have a `command`, a `started_at` and a `finished_at`, whose command matches `gate.sh|nextest|cargo (test|build|clippy|check|rb)|rb.sh|burn.py|yes|docker|stress` and does not start with `tail --pid` or `sleep`. That is 558 jobs. A job overlaps a row when the two windows intersect. The database stamps are UTC: the newest row, 17:27:11.7, was written while `date -u` read 17:27:13.

**Result.** By the number of heavy jobs that overlapped the row's window:

| heavy jobs overlapping | rows | median ms | p90 ms | max ms | `timed_out` | rows above 15 s |
|---|---:|---:|---:|---:|---:|---:|
| 0 | 344 | 9,435 | 20,102 | 29,075 | 0 | 53 (15%) |
| 1 to 2 | 169 | 10,081 | 21,298 | 30,030 | 2 | 30 (18%) |
| 3 or more | 25 | 19,278 | 30,002 | 30,204 | 4 | 19 (76%) |

All six `timed_out` rows in the range overlapped at least one recorded heavy job, and all six belong to session `e4a747a2`:

- 317090 (2026-11-11 22:08:19), 2 jobs: a `gate.sh` and a `rustfmt` chain.
- 317132 (22:12:05), 4 jobs: three `gate.sh` runs and a `docker build`.
- 321884 (2026-11-12 08:18:21), 5 jobs, and 321933 (08:21:38), 3 jobs: both overlap my `burn.py` window 08:17:11 to 08:24:11, a `gate.sh` and an `nextest` run.
- 323238 (09:28:17), 4 jobs: a `gate.sh`, my `burn.py` window 09:26:03 to 09:32:43 and an `nextest` run.
- 325690 (14:03:09, 30,030 ms), 1 job: my discarded confirmation run of [[bug-fix-session-log:F-238]], `cargo nextest run --workspace --no-fail-fast --stress-count 20`, 14:01:48 to 14:27:30. This row is new: it was written after the 12:30 read above, so the table now holds seven `timed_out` rows in all (the earliest, 2026-11-04, is before the first job record and cannot be joined).

**What it shows.** The share of slow scans is about the same with no recorded heavy job (15%) and with one or two (18%), and jumps to 76% with three or more. Four of the six `timed_out` rows fall in the three-or-more class, two in the one-to-two class, none in the zero class. This agrees with the earlier readings: the slow and timed-out scans cluster where the host ran several heavy jobs at once. The job records carry a server pid, not a session id, and I did not map pids to sessions, so I cannot say which session ran the gate runs in those windows. I know only that the `burn.py` windows and the stress run were mine, and that all six rows belong to session `e4a747a2`.

**What it does not show.**

- Cause. The three-or-more class has 25 rows. Some of the jobs counted may belong to the scanning session, `e4a747a2`, itself, because I did not map the server pids to sessions. I ran no scan with the load removed.
- A quiet host in the zero class. A foreground command leaves no record, so 53 slow rows with no recorded job say only that no background job was recorded, not that the host was idle. The median there, 9.4 s, matches the quiet floor of 8 to 14 s that the section above measured.
- Load in proportion. A job counts as one, whether it is a single `cargo test` or a `gate.sh` that starts four lanes.
- Anything before 2026-11-07, because the job records start then. It also does not cover the 11-04 `timed_out` row.
- Whether row 325690's binary held the 60 s ceiling (`31d138b1a`). The row says 30,030 ms, which suggests it did not, but I did not check when that session's server was rebuilt.

**Records left out.** Six heavy job records have no `finished_at` (state `running`). I checked: their job and server processes are all dead, so they are stale records, and I did not count them as load. Five date from 2026-11-08 and 2026-11-09. The sixth is my own stress run of 2026-11-14 10:32 to 10:58, which I know ended at 10:58:35, so rows in that span are undercounted.

**A mistake of mine in the first run, caught before it was written here.** My first version computed the window start with `datetime.timestamp()` on a naive UTC value, which assumes local time (UTC+2 here), so each window began two hours too early. It reported 29 to 44 overlapping jobs for the `timed_out` rows, and the jobs it listed began 90 minutes before the row. The wrong table (0 heavy: 24 rows; 3 or more: 421 rows) was not recorded anywhere. I found it by reading the listed jobs against the row's time. Bug-fix-session-log [[bug-fix-session-log:F-240]] holds the entry.

## References
- `docs/issues/2026-10-31-a-timed-out-filter-test-fails-in-the-loaded-gate-and-passes-alone.md`

## Closed

Not reproduced on HEAD bb40a5ffc (2026-12-18), under the filing's own load. The whole `--lib` suite (`--no-default-features`, 13305 tests) ran pinned to four cores (60-63) with 64 `yes` loops: 13305 passed, 0 failed, 13 slow, 3822 s. The filing: 5394 tests, 1600 s, 8 failed. All 8 named tests passed, in 0.2 s to 6 s in the full run. A targeted loaded run of the 8 tests plus the 5 usage-row tests of the sibling entry (3 iterations, same load) passed 13 of 13 each time; the LSP test took 48 s once, in the first cold iteration (the request limit is 30 s), and 5.8 s after.

Limits. One full run, as in the filing; the filing ran older code. No cause was found or removed, so `wontfix` here means "not reproducible at the filing's own load", not "fixed". The 8 tests still depend on a clock or a subprocess. If one fails in the gate, file a new entry with its output. A loaded scan on 2026-12-17 (32 loops, `--lib`, 13222 tests) failed only two other tests, fixed in 5441a59ef.
