---
id: f7959fee0b6d34af
kind: bug
status: zombie
title: 'adversarial_query_shapes test failed once in the LEAN lane: the cat -n page walk ended at 700 of 3000 lines'
tags:
- cluster/unclassified
last_observed: 2026-11-20
opened: 2026-11-20
owner: marius
severity: low
unverified: Cause unknown; one failure, two passing reruns; the failing page and its hint were not captured beyond the summary.
---

# BUG: adversarial_query_shapes_get_a_route_that_returns_their_own_output failed once in the LEAN lane, cat -n page walk ended at 700 of 3000 lines

## Summary

In one full gate run the LEAN lane (`cargo nextest run --workspace --no-default-features`) failed one test of 11848: `tools::run_command::tests::adversarial_query_shapes_get_a_route_that_returns_their_own_output`. Row `#19 "cat -n {A}"` followed the hints to 700 lines where the shell prints 3000. The DEFAULT lane passed the same test in the same gate run. Two reruns on the same tree passed. The cause is not known.

## Class fit

No class in the roster is chosen yet: the trait of a class cannot be read from a failure whose mechanism is unknown, and forcing a fit corrupts the counts that promotion reads. The sanctioned `cluster/unclassified` tag is used until the cause is found, and the tag is changed then.

## Symptom (Effect)

`check_adversarial_table` (`src/tools/run_command/tests.rs`, near line 12609) reported one failure and no other: `#19 "cat -n {A}": following the hints returned 700 lines, want 3000`. `follow_pager_to_the_end` (near line 11881) stops when a page's hint names no next route, so one page in the walk carried no route, or the walk hit the end early. The test took 48.3 s in that lane.

## Reproduction

Not reproduced. The gate run that failed was `./scripts/gate.sh` on commit `6b179324b` (branch `feat/doc-minors-20261120`, a change that touches only `src/librarian/advertised.rs`, `src/librarian/tools/artifact.rs`, `src/librarian/tools/librarian.rs` and one comment in `src/server.rs`).

- The test alone in the LEAN configuration: `scripts/with-slot.sh cargo nextest run --workspace --no-default-features adversarial_query_shapes_get_a_route_that_returns_their_own_output` passed in 24.0 s.
- The whole LEAN lane alone, same command without the filter: 11848 passed, 0 failed; this test took 28.1 s.

## Environment

Gate lane times of the failing run: TOTAL 534 s, PYTHON 223 s, FMT 5 s, CLIPPY 154 s, LEAN 194 s, DEFAULT 181 s. The Python lane ran beside the Rust lanes (the gate says so). Date 2026-11-20. The tree was a private worktree, not the shared checkout.

## Root cause

Unknown. A slow lane alone does not explain it: gate logs kept under `docs/trackers/ecc-integration/evidence/` show this test passing in 25 to 54 s (for example 53.4 s in `2026-11-09-callgraph-prompt-surface/gate.log` and 54.4 s in `2026-11-09-create-finalization-dogfood/final-gate.log`), against 48.3 s in the failing run.

## Evidence

The failing output was read from the gate's log on 2026-11-20: `test result: FAILED. 0 passed; 1 failed; ... finished in 48.26s`, the line `#19 "cat -n {A}": following the hints returned 700 lines, want 3000`, and the failure list before `all:` holds that one line only. The `all:` table lists the class of every evaluated row; rows #00 to #21 were read. The log buffer expires with the session. The first three lines above are the part that matters.

## Hypotheses tried

- The change under test caused it: no. The change does not touch `run_command`, and two reruns on the same tree passed.
- A slow machine caused it: not supported. See Root cause.
- Nothing else was tried. The test body, the helper and the page-walk helper were read; none was run under a debugger.

## Fix

None.

## Tests added

N/A: the defect is not located. A fix needs a regression test that fails when a page of `cat -n {A}` carries no next route.

## Workarounds

Rerun the LEAN lane alone. It passed. A second full `./scripts/gate.sh` on the rebased head `b137b16f5` (same change, 2026-11-20) was green in every lane: LEAN 11848 passed, this test included. That makes one failure in three runs of the LEAN lane for this change (two commits that differ only by rebased docs), plus one passing run of the test alone.

## Resume

If the failure recurs, keep the full log of the failing lane first (the whole `stderr` block of the test), because the failing page and its hint are in it and not in the summary line. Then read `follow_pager_to_the_end` for what a page without a next route looks like, and compare the hint of the short page with the hint of a full one.

## References

- `src/tools/run_command/tests.rs`: `adversarial_query_shapes_get_a_route_that_returns_their_own_output`, `check_adversarial_table`, `follow_pager_to_the_end`.
