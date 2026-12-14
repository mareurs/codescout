---
kind: entry
status: dropped
title: 'Gate speed measurements (2026-11-01): RESULT: the real gate on nextest (2026-11-01, branch feat/gate-nextest-20261101 at a1d7ca6c5 before two rebases; MERGED fast-forward into experiments at d510270e4 on 2026-11-01, NOT pushed; the merged-result gate on 9e6920f1f gave TOTAL=497 PYTHON=144 FMT=4 CLIPPY=70 LEAN=105 DEFAULT=174, lean 5960/5960 and default 8797/8797, all exits 0; the second rebase added one docs-only peer commit and was checked with issueclusters/resultcaps/committedpaths/doctool_refs, 147/147, not a full gate; ./scripts/gate.sh --check in the worktree)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- GATE SECONDS -> TOTAL=500 PYTHON=146 FMT=4 CLIPPY=76 LEAN=111 DEFAULT=163. Exits: PYTHON_LIGHT=0 FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0. Green.
- Before (e090efdfb, libtest): TOTAL=2007 PYTHON=139 FMT=4 CLIPPY=75 LEAN=272 DEFAULT=1517. So TOTAL 4.0x lower, DEFAULT 9.3x, LEAN 2.5x.
- Load at start/end: 29.16 / 32.57 (load average 1 min), 5 and 15 min averages 31.9/36.9 and 23.5/29.2. The earlier run was also under heavy load. The two trees differ (e090efdfb vs the branch, which has other sessions' commits since), so this is a comparison of two real runs, not of one controlled change.
- LEAN: nextest 5945 tests across 47 binaries, 52.2 s, plus doctests. DEFAULT: nextest 8782 tests across 51 binaries, 64.1 s, plus doctests. Compile: LEAN 56 s, DEFAULT 1 m 31 s in the log; PYTHON and CLIPPY unchanged, so they are now 29% and 15% of TOTAL.
- Doctest steps ran in both lanes (Doc-tests codescout / codescout_embed appear twice).
- The branch's first build of a new worktree path is cold (about 1 m 30 s per profile); the slot tree grew to 18G logical (RAM pool total 29G) because slot-0 held builds for two checkout paths.
- NOT measured: CI runner time (few cores), macOS and Windows behaviour of process-per-test. The first CI run is that evidence.
- CI RESULT, run 41322768679 on 3a39b7b66 (2026-11-01 15:44-15:59Z, 15 min wall): 11 of 32 jobs red, the SAME 11 that were red on the last `cargo test` run 41026635953 on ea3c12600 (2026-10-30): Audit Doc Refs, Shell suites (peer-sessions.sh), Windows-gnu cross (Install MinGW + wine), the test step on macOS x3, Windows x3, ubuntu default and server-stack. Green with nextest: ubuntu local-embed and no-features (each with its doctest step), Feature check (dashboard), Clippy, Format, gate.sh slot pool. So the move added no red job. Test-level failures are NOT known: job logs need an authenticated gh, and the shell here has an invalid GITHUB_TOKEN and a hosts.yml dated 2026-02-22. The ubuntu default job is red in CI and green locally (8801/8801).
- CI DIAGNOSIS (2026-11-01, after the token in ~/.config/shell/secrets.env was replaced; logs via `gh run view 41322768679 --log-failed`, 13 MB, compared test by test with the Oct 30 `cargo test` run 41026635953): (1) ubuntu default and server-stack: the SAME 7 tests failed under both runners (server::guide_hint_tests x6, server::config_reload_tests::the_failed_reload_notice_rides_a_held_destructive_response), all with `unknown tool: 'doc'` - the test server on the runner has no `doc` tool; the seeded empty LIBRARIAN_WORKSPACE is presumably why; pre-existing, not nextest. (2) Windows: all 3 configs now fail to COMPILE the lib tests (`E0433 cannot find unix in os`, src/lsp/watch_fanout.rs:164,194,195,209 `std::os::unix::fs::symlink` without cfg(unix)), from commit eee623216 (2026-10-31, session 1a35461f); on Oct 30 they compiled and 297/40/40 tests failed. Not nextest. (3) macOS: all 262/21/21 old failures still fail; 6/1/1 more fail, all macOS /var -> /private/var path trouble: approve_outside_project_is_independent_of_linked_worktrees (test added 2026-10-31, compares /private/var/... with /var/...), four doc_tool_refs sidecar tests and librarian::indexer the_backfill_writes_a_store_in_batches (`refused_by_read_door: 70`, "reading augmentation sidecar /var/folders/..."). The messages are path/read-door errors, not process-isolation errors; NOT proven by a libtest re-run on macOS. (4) Audit Doc Refs, peer-sessions.sh (9 failed) and Windows-gnu "Install MinGW + wine" fail the same way as before. Rough CI timing, not controlled: ubuntu default 406 s (libtest, 8028 passed) vs 322 s (nextest, 8805 run).
- The token: GITHUB_TOKEN and GITHUB_PERSONAL_ACCESS_TOKEN come from ~/.config/shell/secrets.env, sourced by ~/.bashrc:118 into the shell that launches claude. ~/work/mirela/.envrc exports them too (sessions under mirela/ only). A new value reaches a session only when it starts from a new shell.

**Part of:** [[gate-speed-measurements-2026-11-01]]

## Closed

Archived 2026-12-14 at the operator's word. A measurement of the gate of 2026-11-01 (2007 s with libtest, 500 s with nextest, under heavy load). scripts/gate.sh has been rewritten since (a leased slot pool, a lean and a default lane), so the numbers no longer describe it.
