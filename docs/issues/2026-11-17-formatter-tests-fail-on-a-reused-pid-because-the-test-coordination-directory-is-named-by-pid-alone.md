---
status: fixed
opened: 2026-11-17
closed: 2026-11-17
severity: medium
owner: marius
related: []
tags:
- cluster/shared-resource-carries-no-owner
- testing
kind: bug
---

# BUG: every native-formatter test can fail on a reused pid, because the shared test coordination directory is named by pid and thread alone and is never removed (the original formatter test flakes the same way)

## Summary

Under `cfg(test)`, `coordination_root()` names the coordination directory `/tmp/codescout-native-provenance-test-<pid>-<ThreadId>` and nothing removes it. Process ids wrap, so a later test process with the same pid and thread id inherits the earlier process's directory, including its `unverified-shell-v1` marker, and every trusted-formatter test then fails with "UNKNOWN: uncertified shell descendants remain possible in this coordination domain". The helper is shared, so the original `native_formatter_sanitizes_the_actual_shell_environment` has exactly the exposure of the test Task 5 added next to it.

## Class fit

The directory is a shared resource on a path that anyone can reuse, and it records no owner beyond a pid that a later process can have again, so a process cannot tell whose marker it is reading. This is the trait of the class (no owner carried by the shared resource), and it differs from the class's other members in that the sharing is across time (dead process to new process), not across live peers.

## Symptom (Effect)

The lean gate lane (LEAN=100) failed once in `tools::provenance_fence_context::tests::native_formatter_keeps_its_sanitized_path_without_the_codescout_link_dir`:

```
called `Result::unwrap()` on an `Err` value: UNKNOWN: uncertified shell descendants remain possible in this coordination domain
```

A rerun passed, and the test alone passed 3 of 3.

## Reproduction

Deterministic: run one test in a process whose pid already has a stale directory with the marker.

```
sh -c 'for t in 1 2 3; do r="/tmp/codescout-native-provenance-test-$$-ThreadId($t)"; mkdir -m 700 "$r" && mkdir "$r/.codescout" && : > "$r/.codescout/unverified-shell-v1"; done; exec <lean test binary> --exact tools::provenance_fence_context::tests::<test> --test-threads=1'
```

Before the fix both `native_formatter_sanitizes_the_actual_shell_environment` and `native_formatter_keeps_its_sanitized_path_without_the_codescout_link_dir` fail with the text above; after the fix both pass. By chance: 900-run and 300-run loops of one test per process (lean `--no-default-features` test binary, built at the parent of the fix), measured 2026-11-17.

## Environment

Linux, `kernel.pid_max` 4194304, uptime since 2026-11-11, `/tmp` not cleared. Branch `feat/script-runner-20261117`. Gate lean lane: `cargo nextest run --workspace --no-default-features`.

## Root cause

`coordination_root()` under `cfg(test)` builds the path from `std::process::id()` and `std::thread::current().id()` only (`src/tools/native_provenance_fence.rs`, the `#[cfg(test)] let root` block) and creates it with `AlreadyExists` accepted. `scope_root` writes the marker for every `run_command` scope that is not a trusted formatter (`src/tools/provenance_fence_context.rs`, `mark_unverified_shell`), and `certificate()` refuses a formatter when the marker exists (`has_unverified_shell`, the "uncertified shell descendants" refusal). No test removes the directory, so a directory written by a dead process stays. Once the pid counter wraps, a new process with the same pid and thread id (`ThreadId(2)` under nextest) reads the old marker.

measured 2026-11-17: `/tmp` held 61588 `codescout-native-provenance-test-*` directories, 18410 with the marker, 17688 of those for `ThreadId(2)` (about 0.42% of the 4194304 pids); stale directories had pids up to 4191277 while the live pid counter was at about 2.8 million, so the counter had wrapped. The 2 failing runs of the instrumented loop, whose process ids were recorded, each used a directory and marker created 97511 s (27 h) before the run started.

## Evidence

Failing runs of the loop that records the pid (unfixed binary):

```
FAIL pid=3786185 dir=ThreadId(2) run_start=1794916615.08 dir_birth=1794819104 marker_birth=1794819104 text=[UNKNOWN: uncertified shell descendants remain possible in this coordination domain]
FAIL pid=3786251 dir=ThreadId(2) run_start=1794916615.24 dir_birth=1794819104 marker_birth=1794819104 text=[UNKNOWN: uncertified shell descendants remain possible in this coordination domain]
```

Failure counts, one test per process, unfixed: mine 2/300 and 2/900, original 2/300, whole module (18 tests in one process) 0/100. Fixed: mine 0/900, original 0/900, module 0/100.

## Hypotheses tried

1. **Hypothesis:** another test spawning shells in the same domain at the same time. **Test:** read `coordination_root` and the marker writer: the domain is per process and per thread, so a peer test cannot write into it. **Verdict:** rejected.
2. **Hypothesis:** the fork race recorded in `docs/issues/archive/2026-11-09-fmt-mine-is-refused-for-as-long-as-the-rust-analyzer-mux-lives-because-it-inherits-the-provenance-lock.md`. **Test:** that race reads "would block", and this failure is the marker text. **Verdict:** rejected.
3. **Hypothesis:** a reused pid finds a stale marker. **Test:** the deterministic reproduction above, and the instrumented loop (pre-existing directory and marker on every failure). **Verdict:** confirmed.

## Fix

The `cfg(test)` root is `/tmp/codescout-native-provenance-test-<pid>-<first-use time in ns>-<ThreadId>` (`src/tools/native_provenance_fence.rs`); the first-use time (the time of the process's first `coordination_root` call, not its start) is read once per process, so two processes never share a name and one thread keeps one root. Production code is unchanged. Mitigation outside the code: the 61588 stale directories are still in `/tmp` (the fix stops them mattering, it does not remove them); they are tracked in the bug "test coordination directories in /tmp are never removed and exhaust tmpfs inodes".

## Fix provenance

- **SHA:** `1d579374b2659c50935f2f4551d20a80e560cfbb` (`feat/script-runner-20261117`)
- **patch-id:** `1709bf8567aebc5ec81add12ee4c1118b675bb97`

## Tests added

`a_test_coordination_root_is_not_a_directory_an_earlier_process_left_under_the_same_pid` in `src/tools/native_provenance_fence/tests.rs`: plants the old-style directory with a marker for this pid and thread, then asserts the root differs, is stable across two calls, and holds no marker. It fails on the code before the fix (root equals the planted directory).

## Workarounds

Rerun the lane; or remove `/tmp/codescout-native-provenance-test-*` (safe when no test is running).

## Resume

N/A once fixed. Open point: nothing deletes these directories, so `/tmp` still grows by one directory per test process; a cleanup is a separate decision.

## References

- `src/tools/native_provenance_fence.rs`, `src/tools/provenance_fence_context.rs`, `src/tools/provenance_fence_context_tests.rs`
- `.superpowers/sdd/2026-11-17-python-script-runner/task-5-report.md`, section "Round 2 (flake)"
