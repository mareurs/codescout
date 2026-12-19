---
kind: entry
status: mitigated
title: Long TMPDIR prevents mux-manager tests from binding their Unix sockets
closed: 2026-12-01
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 mitigated created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
severity: med
status_since: 2026-12-01
unverified: 'Fixed for the family the record reports: seven lsp::manager tests (the six named plus a_mux_this_call_spawned_that_loses_the_lock_race_connects_to_the_winner) failed with XDG_RUNTIME_DIR unset and a 41-byte TMPDIR, and pass after the fix. The tempfile::tempdir() family: eight tests failed at an 88-byte TMPDIR and pass after 3f480c0d9; a longer TMPDIR than 88 bytes was not tried. Not fixed: (1) PRODUCTION: with XDG_RUNTIME_DIR unset the real mux cannot bind from a TMPDIR of 52 bytes (rust), measured on Linux; shorter limits for longer language names, see Production exposure. (2) macOS thresholds are computed, not measured; the typical macOS TMPDIR length is recalled. Windows: lint only, no test run.'
---

## Summary

With TMPDIR=/var/tmp/codescout-producer-gate-yla5quaz, six mux-manager tests failed in each full-gate Rust lane. With TMPDIR=/var/tmp, the same lean binary's whole lsp::manager::tests module passed: 73 passed, 0 failed, 5 ignored. Production source was unchanged.

## Symptom (Effect)

The failed tests were a_mux_started_by_a_third_process_in_the_gap_after_the_holder_died_is_waited_for, a_mux_this_call_spawned_is_connected_to_although_it_answers_its_init_late, a_peer_mux_that_accepts_but_never_sends_init_is_wedged_and_remembered, a_remembered_wedged_mux_is_still_tried_once_and_connects_when_it_has_come_up, a_replacement_holder_that_is_still_starting_is_not_remembered_as_a_wedged_mux and a_silent_socket_whose_holder_died_is_not_remembered_as_a_wedged_mux.

Observed errors: “path must be shorter than SUN_LEN” and, in the fake-mux subprocess, “AF_UNIX path too long”.

## Reproduction

At research worktree HEAD 0cb5ca9f48791ff81f769de48b4679d2f78a7bfa, launch ./scripts/gate.sh with a private directory under /var/tmp as TMPDIR. The exact failed directory was /var/tmp/codescout-producer-gate-yla5quaz. Both lean and default failed the six named tests.

Control: use the same compiled lean binary with TMPDIR=/var/tmp and filter lsp::manager::tests::. Observed 73 passed, 0 failed, 5 ignored.

## Environment

Linux; /tmp/codescout-real-task-20261024. An unrelated /tmp/.git marker required an alternate temporary root. That marker was left untouched.

## Root cause

src/lsp/mux/mod.rs::socket_path_for_workspace appends the socket name to mux_dir. In tests, mux_dir adds a per-process scratch directory below per_user_mux_dir. The observed full socket paths exceed the Unix bind limit. src/lsp/manager.rs::tests::silent_mux unwraps UnixListener::bind; the named peer-mux test reaches it with that derived path.

This does not establish a production runtime failure under a supported launcher.

## Evidence

Main checkout .codescout/resident-private/producer-status-pilot-20261028 contains isolated-gate.log, isolated-gate-result.json, short-temp-mux.log and short-temp-probe.json. The full failed lanes preserve actual names and bind errors; the short-path control uses the identical lean binary.

## Hypotheses tried

Shorten TMPDIR to /var/tmp: all active tests in the targeted mux module pass without source edits.

## Fix

Applied 2026-11-04. In test builds `mux_dir()` now nests its per-process scratch dir in `test_mux_base()` (`src/lsp/mux/mod.rs`). That is the per-user runtime dir when a socket path below it fits, and otherwise the same private dir rooted at `/tmp` (`short_per_user_runtime_dir` in `src/socket_discovery.rs`, built on the same `runtime_dir_from`, so the ownership checks are the same). The budget `TEST_MUX_BASE_MAX` is 37 bytes, derived from the longest path a test builds against the macOS limit of 103 bytes. Production is unchanged.

The existing test `socket_and_lock_share_a_parent_inside_the_per_user_dir` compared the parent with `per_user_mux_dir()`; it now compares with `test_mux_base()`, which keeps its intent (inside a private per-user dir, never bare `temp_dir()`).

## Tests added

Three tests in `src/lsp/mux/mod.rs`: `a_per_user_dir_with_room_for_the_longest_test_socket_path_is_kept`, `a_per_user_dir_one_byte_over_the_budget_is_not_used` and `the_budget_keeps_the_longest_test_socket_path_within_the_bind_limit`. They were red as compile errors (the symbols did not exist) and are green.

The end-to-end evidence is a run, not a test, because it needs a controlled environment: `env -u XDG_RUNTIME_DIR TMPDIR=<41-byte dir> scripts/with-slot.sh cargo test --lib lsp::` gave 244 passed and 1 failed before the existing-test update, then 245 passed and 0 failed after. Before the fix, the same environment failed seven `lsp::manager` tests with `path must be shorter than SUN_LEN` (70 passed, 7 failed).

## Workarounds

Use a short writable temporary root without repository markers above it. TMPDIR=/var/tmp passed the targeted module here.

## Resume

The reported family is fixed. The `tempfile::tempdir()` family is fixed for the tests that fail at a 88-byte TMPDIR, in `3f480c0d9` (`experiments`, patch-id `98a48111186cb7b240938e8da4def18776b13182`): eight `lsp::manager` tests now build their socket directory with `short_sock_dir()`, a helper that roots it under the same `/tmp/codescout-<uid>` base as `short_per_user_runtime_dir()`.

Measured on Linux with `XDG_RUNTIME_DIR` as set in this session and an 88-byte TMPDIR: before the change `cargo test --lib lsp::manager` gave 69 passed, 8 failed, 5 ignored; after it, 77 passed, 0 failed, 5 ignored. The eight were `connect_to_mux_waits_for_a_peer_mux_that_binds_its_socket_late`, `connect_to_mux_gives_up_on_a_socket_that_never_sends_its_init_message`, `a_silent_socket_ends_the_connect_when_the_window_ends`, `a_silent_socket_that_appears_late_still_ends_the_connect_with_the_window`, `a_window_of_zero_still_lets_a_live_mux_send_its_init_message`, `an_attempts_init_bound_is_what_is_left_of_the_window_and_never_below_the_floor`, `a_mux_we_just_spawned_gets_the_full_init_bound_not_the_connect_window` and `an_attempt_that_gets_no_init_message_closes_its_connection_and_leaves_no_task`.

Not done: two other `lsp::manager` tests join `mux.sock` under a `tempdir()` and did not fail at 88 bytes; they were not changed and a longer TMPDIR was not tried. The production exposure and the macOS thresholds below are unchanged.

## Fix provenance

- **SHA:** `d045d7fbb` (`experiments`)
- **patch-id:** `409fa1e6c8ef5bd02e2d3137d6d2e90efbca028e`

Gate on the fix tree: `./scripts/gate.sh` exited 0 (FMT 0, CLIPPY 0, LEAN 0, DEFAULT 0; 5996 and 8858 tests passed). The first gate run failed `result_caps every_cap_constant_is_classified` on two new constants; they were classified `NOT_A_CAP` and the second run was green.

## Production exposure (measured and computed 2026-11-04)

The fix above is `cfg(test)`. Production has no length check: `mux_dir()` is `per_user_mux_dir()` unchanged, so with `XDG_RUNTIME_DIR` unset the socket path is `<TMPDIR>/codescout-<uid>/codescout-<language>-mux-<16 hex>.sock`.

**Measured (Linux, uid 1000).** The real binary `target/release/codescout mux` (built after the fix; the fix does not change it), a stand-in LSP server that answers `initialize` (the mux binds its socket only after that handshake, `src/lsp/mux/process.rs` step 4), `XDG_RUNTIME_DIR` unset, the `rust` socket name:

| TMPDIR bytes | socket bytes | result |
|---|---|---|
| 26, 41, 50, 51 | 82 to 107 | bound |
| 52, 53, 60, 80 | 108 to 136 | `failed to bind socket` (from `process.rs:281`) |

The failure is a visible error, not a silent one, but it names no limit and suggests no remedy. The first probe, with `sleep` as the server, showed no socket at any length: it measured the handshake, not the bind. The probe scripts are not committed (they were in the session scratchpad).

**Pinned per language.** The test `the_longest_tmpdir_that_binds_a_production_socket_is_pinned_per_language` (`src/lsp/mux/mod.rs`, commit `ccbd3379f`) derives the longest `TMPDIR`, in bytes without a trailing slash, from the real file name. A mutation of the file name (`.sock` to `.sck`) made it fail, and it was restored.

| Language | macOS, uid 501, 103 bytes (computed) | Linux, uid 1000, 107 bytes |
|---|---|---|
| `c` | 51 | 54 |
| `go` | 50 | 53 |
| `tsx`, `jsx`, `cpp`, `css` | 49 | 52 |
| `rust`, `java`, `ruby`, `html`, `scss`, `less`, `bash` | 48 | 51 |
| `python`, `kotlin`, `csharp` | 46 | 49 |
| `typescript`, `javascript` | 42 | 45 |

Only the Linux `rust` row (51 binds, 52 fails) was run. Every other cell is arithmetic on the same layout.

**macOS exposure, not measured.** No Mac was available. If the per-user temp dir there has the shape `/var/folders/xx/<30 characters>/T` (about 48 bytes; recalled, not read from a Mac) and `XDG_RUNTIME_DIR` is unset, then `python`, `kotlin`, `csharp`, `typescript` and `javascript` cannot bind a mux socket. `std::env::temp_dir()` on macOS usually ends in a slash, which may move each threshold by one byte.

**Windows.** The mux and the socket tests are `cfg(unix)`, so the limit does not apply. `scripts/build-windows.sh clippy --all-targets -- -D warnings` (target `x86_64-pc-windows-gnu`) exited 0 on the fix; the tests were not run under wine.

**Options for production, not decided.**
1. A deterministic fallback in `per_user_runtime_dir()`: when the joined path would exceed the limit, use `/tmp/codescout-<uid>` with the same ownership checks. Processes with the same environment reach the same path. It covers macOS, and it changes a security-relevant module.
2. A clear error only: when `bind` fails on length, say so and suggest `XDG_RUNTIME_DIR`. It repairs nothing.

The operator should decide after someone measures `TMPDIR` on a real Mac.

## References

- The fresh pilot and gate record exists only on the research branches, in commit `1023edc17` (`docs/research/2026-10-28-fresh-producer-status-pilot.md`); it is not on `experiments`. Read it with `git show 1023edc17:docs/research/2026-10-28-fresh-producer-status-pilot.md`.

## Now

Read-only re-check at the bytes, 2026-12-20, HEAD c1592d562 (branch experiments). Verdict: still mitigated, and the "Not done" note above understates what is left.

The two tests named under "Not done" (`a_holder_that_dies_just_before_the_deadline_is_reported_gone_not_wedged`, `connect_to_mux_stops_waiting_when_the_lock_holder_dies`, both in `src/lsp/manager.rs`) never bind: they call `connect_to_mux` on a path that does not exist, and a connect error is one failed attempt in the retry loop. They are not a risk (read, not run).

Tests that bind a Unix socket under `tempfile::tempdir()` and are not covered by `short_sock_dir()` or `test_mux_base()`. Lengths are arithmetic from the code (`tempdir()` adds `/.tmpXXXXXX`, 11 bytes; Linux `sun_path` limit 107), not measured. "Fits up to" is the longest TMPDIR that still binds.
- `src/lsp/mux/process.rs:1305` (`mux.sock`, up to 87) and `:1350` (`mux-age.sock`, up to 83)
- `src/lsp/client.rs:3486`, `:5952`, `:5985` (`mux.sock`, up to 87); `:5550`, `:5600` (`peer.sock`, up to 86); `:6035` (`init-peer.sock`, up to 81); `:4824` and `:5055` (rust-analyzer, skipped when it is missing)
- `src/peer/server.rs:507`, `:563`, `:755`, `:785`, `:816`, `:881` and `src/peer/client.rs:118` (`peer.sock`, up to 86)
- `src/cli/boxes/record.rs:368` (`messaging.sock`, up to 81), `src/util/fs.rs:3278` (`sock`, up to 91), `tests/mux_event_loop_cancel_repro.rs:118` (`m.sock`, up to 89)

Spot-checked by reading: `process.rs:1305` and `peer/server.rs:507` put the socket under a `tempdir()`; `peer.sock` at an 88-byte TMPDIR is 109 bytes. The rest of the list is the verifier's reading and was not re-read.

Exposure: the gate uses a TMPDIR of about 34 bytes and a typical macOS TMPDIR is about 49, so the failing range (about 81 to 91 bytes) is a setup the project does not use. The entry's earlier measurement filtered `lsp::manager` only, so these tests were never run at a long TMPDIR. Not re-run here.

Not done: a run of the full test set at an 88-byte TMPDIR, and the change that would cover the list (`short_sock_dir()` or `test_mux_base()` in each).
