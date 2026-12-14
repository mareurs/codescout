---
id: 87cfa556ce471ef7
kind: bug
status: fixed
title: Attribution directory-swap test intermittently returns no diagnostic in the default gate
owners:
- marius
tags:
- cluster/unclassified
- testing
closed: 2026-11-04
opened: 2026-10-28
severity: medium
unverified: One run on experiments (0.77 s). Not run under load or repeated. The security assertion (the swapped-in script does not run) was not mutation-tested here. Linux only. The research-branch failure itself was not reproduced.
---

# BUG: Attribution directory-swap test intermittently returns no diagnostic in the default gate

## Summary

The default library gate failed its existing directory-swap regression test with a missing fallback diagnostic; the exact test passed once in isolation afterward.

## Class fit

The failing behavior is measured but its mechanism is not established, so cluster/unclassified preserves the uncertainty. Unlike a confirmed security regression, the observed test failure did not report execution of the hostile marker.

## Symptom (Effect)

At src/tools/run_command/attribution.rs:1338, the world-writable variant reported: "the refusal must fall back, not go silent or run it; got None". The assertion that the hostile marker was absent had already passed.

## Reproduction

Run ./scripts/gate.sh --check in the named worktree. One observed default library result was 7880 passed, 2 failed, 14 ignored. This is an intermittent observation, not a deterministic recipe. The named test tools::run_command::attribution::tests::dir_trust::a_directory_swapped_in_after_first_use_is_not_run passed alone in 59.99 seconds; log gate-probe-a_directory_swapped_in_after_first_use_is_not_run.log.

## Environment

Observed 2026-10-28 in research worktree /tmp/codescout-real-task-20261024 at f41b306b4c17bdb9bddc5cecf3e1baead8640ee8. Source/build input hashes were unchanged throughout the gate. The gate used a private short /var/tmp directory and its leased Cargo pool.

## Root cause

The engine this test calls, `wip_author_diagnostic_in`, ran with the default attribution env: it scanned every transcript under `$HOME/.claude*` and `$HOME/.codex*` against a 30 s ceiling, and returned `None` on a timeout. On a busy machine that scan took 16 to 25 s, and under load it crossed the ceiling, so the test's own precondition (the engine answers on a clean directory) or its fallback assertion saw `None`. Established by bug `20927ccfe293c34e` (its `## Root cause` for the attribution tests); this record's own isolated pass of 59.99 s fits a scan of that length.

## Evidence

Private evidence: .codescout/resident-private/independent-transfer-20261028/gate.log, gate-result.json, gate-isolated-probes.json and the named isolated probe log. These are retained locally in the main repository and excluded from Git.


### 2026-11-07 frozen research checkout observation

The unchanged research adapter checkout at fe8bb4b34f5e7912f9b16c4c0bf1ff73a3a10a23 still contains AttributionEnv::default() in the directory-swap test; b33315316 is not its ancestor (git merge-base --is-ancestor exited 1). Its required source gate failed the same fallback assertion in both lanes: lean 5239 passed/1 failed/11 ignored (symlink variant), default 7881 passed/1 failed/14 ignored (world-writable variant). Python light, formatting and clippy exited 0. The hostile-marker assertion preceding the fallback assertion did not fail. Source HEAD/status were unchanged before and after; full gate wall time 940.38 seconds. This is an observation on the pre-fix research source, not evidence that the fix on experiments regressed.

Resident evidence: /home/marius/.cache/codescout-resident/codescout/differential-oracle-20261107/reused-source-gate.log and source-gate-process.json. Dependent admission timed out without a provider call or reading credentials. No experiment outcome was scored from this failure. The precise timing cause in this new run is not instrumented; the known real-history scan mechanism is a lead, not a new measured attribution. A separate targeted control uses an empty transcript history without modifying source; it does not retroactively turn the failed gate green.

### 2026-11-09 pinned-source gate observation

The new research/evidence-protocol-20261109 worktree at the same fe8bb4b34f5e7912f9b16c4c0bf1ff73a3a10a23 base ran its source gate. Python light/FMT/CLIPPY/LEAN exited0; DEFAULT failed the existing directory-swap test at attribution.rs:1338 with the symlink fallback got None assertion. Result7881passed/1failed/14ignored,2250.96s for that library run. No Rust/source test was edited for the new Python effort package. This is another observation on the previously documented pre-fix source, not a claim of regression on current experiments. The failed gate remains failed; no broad rerun or product patch was made. Evidence is preserved with the onboarding readiness audit. The exact timing cause of this occurrence was not instrumented.

### 2026-11-09 short-root gate and empty-history controls

A later full gate on the unchanged fe8bb4b34f5e7912f9b16c4c0bf1ff73a3a10a23 research base failed four attribution tests in DEFAULT: directory-swap fallback plus the main-arm, buffer-only-arm and bounded-many-files WIP-author assertions. All returned None. Other failures in that gate had separate temporary-path and fixture-pollution causes; they are recorded in the native qualification report. This full gate remains FAILED.

Same-source focused controls used TMPDIR=/var/tmp/ep9-01a15, FILE_PROVENANCE_ROOTS pointing to an empty owned directory, and FILE_PROVENANCE_CODEX_ROOTS_JSON=[]; source/no_history contracts were read before choosing these overrides. The four a_red_ tests passed in 0.81s, including all three previously failing WIP-author tests. The directory-swap test passed separately in 0.71s. Both jobs exited 0. No Rust source was edited, no fix was cherry-picked and no whole-gate rerun was made. This supports the known real-history dependency as a lead; the original failing run's timing cause was not instrumented.

Completed logs gate-attribution-empty-history.log and gate-directory-empty-history.log are retained in the effort-steering native-phase-cli-20261109 evidence directory with hashes in verification-summary.json. No repair outcome or paid request was produced.

## Hypotheses tried

- Running the exact named test alone with a short private /var/tmp directory: passed once.
- Parallel load and filesystem resource pressure are unproven hypotheses. The same session separately observed /tmp quota exhaustion during experiment preparation, but this does not establish the cause of a /var/tmp test failure.

## Fix

Already on `experiments`, under bug `20927ccfe293c34e`, which this record, written in a research worktree on 2026-10-28, did not know. Commit `b33315316` (2026-10-31) makes four attribution tests, this one included, scan an empty history through `no_history()` in `src/tools/run_command/attribution.rs`: the same engine and the same output, with `FILE_PROVENANCE_ROOTS` pointing at an empty directory. The test's hostile-marker and fallback assertions are unchanged. This record is a duplicate of that work.

## Tests added

None in this change. Measured 2026-11-04 on `experiments`: `tools::run_command::attribution::tests::dir_trust::a_directory_swapped_in_after_first_use_is_not_run` passes in 0.77 s (1 passed, 0 failed), against the 59.99 s this record saw in isolation on the research branch.

## Workarounds

Keep the failed full-gate result visible. An isolated pass does not turn the full gate green.

## Resume

Nothing open on `experiments` for this test. A deadline on a REAL history corpus is the product limit that `20927ccfe293c34e` still tracks.

## Fix provenance

- **SHA:** `b33315316` (`experiments`)
- **patch-id:** `3449c12dd208615c1fcb7a069a59b015c0be17c9`

The commit is an ancestor of `origin/experiments`. I did not run a loaded or 60-iteration sample of this test.

## References

- Bug `20927ccfe293c34e`: the attribution tests and the product limit.
- The existing hardening change and test are in `2026-10-17-attribution-helper-runs-python-from-a-predictable-shared-temp-directory.md`. Its security defect is not asserted to have recurred.
