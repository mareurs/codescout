---
kind: entry
status: wontfix
title: Mux watchdog split-frame control receives only init during full gate
closed: 2026-12-05
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 investigating created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-05 investigating -> wontfix codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
severity: medium
status_since: 2026-12-05
unverified: Single observed default-lane failure. Root cause and load/timing attribution unproven; no new Rust fix has been applied.
---

## Summary

A fresh full product gate on the isolated effort-steering branch failed only the default-lane integration test the_watchdog_tick_during_a_split_frame_does_not_kill_the_mux. It received init but neither expected window/logMessage frame before its15-second observation window ended.

## Symptom (Effect)

Assertion at tests/mux_event_loop_cancel_repro.rs:206: left=[init], right=[init,window/logMessage,window/logMessage],95 bytes captured. Four-test target:3 passed,1 failed; elapsed15.77s. The lean lane in the same gate passes that test, and the prior full gate passed. Current new production changes are Python-only.

## Reproduction

Resident evidence-cohort-20261110/gate-embedding-profile-final.log records DEFAULT=101, other lanes0. The test runs a fake LSP that splits a frame at9s and finishes after3s, while the client watches15s. The helper launches the real mux and discards mux stderr. An isolated replay through scripts/with-slot.sh is running; preserve the failed full gate regardless of replay result.

## Root cause

Unconfirmed. The narrow remaining time after the scheduled frame completion is a candidate timing dependency, not established causation. An alive mux with only init could also reflect stalled reading/delivery. No Python profile code is on this Rust control's path.

## Evidence

The full log contains the lean pass and default failure. Source helpers run_mux_against_a_split_frame and assert_alive_and_client_served were read. Earlier product gate log is gate-ordinary-native-v1.log and remains intact.

## Isolated replay and source comparison — 2026-11-10

The exact failing default-feature test was rerun with scripts/with-slot.sh, obtaining the same slot0 lease and existing target binary:1 passed,0 failed,3 filtered,15.68s. The original failed gate took about51 minutes overall; job record532382-bfc3fc33-bg_00000077 records exit1. This confirms differing outcomes across executions and does not identify the cause. Current main has the same15-second watchdog test; the latest file history is the original cancellation correction and strengthened client-delivery assertion, not an unported timing fix. No Rust file was edited, no assertion was weakened and no fresh all-green product gate is claimed.

Keep the profile source as uncommitted WIP and preserve its exact bytes/review/controls in a custody archive. Relevant Python suites and live native profile controls pass independently. The product test issue remains investigating and outside the generic repair mechanism implementation.

## Fix

None. First reproduce in isolation and compare current main source/history before considering a change. Do not weaken the assertion or silently replace the failed gate with a retry.

## Tests added

None; this is the existing real mux integration control. No new experiment/provider run was started.

## Workarounds

Research source/capsule commit is held until the verification result is explained and accurately recorded.

## Load replay — 2026-12-04

Hypothesis tested: the 3 s margin (frame finished at about 12 s of the fake server's clock, client watches 15 s after `ready`) is lost to CPU starvation. Test binary of `mux_event_loop_cancel_repro` run directly, only `the_watchdog_tick_during_a_split_frame_does_not_kill_the_mux`, with the test and the load pinned by `taskset -c 0,1` (peers untouched): 3/3 pass idle (15.65 s); 3/3 pass with 8 busy loops (5:1, 16.0 s); 4/4 pass with 32 busy loops (16:1, 16.7 to 16.9 s). The test took 1 to 1.2 s longer under load, never the 3 s of margin. So starvation of that size does not reproduce the red; it is not shown to be the cause. Not tried: memory pressure and a full swap (the failed gate ran at a much higher machine load), a stall of the Python fake server, or many gates at once. Still unexplained; the status stays investigating.

## Resume

Read isolated replay, compare current main implementation and any known upstream correction. If unexplained, retain the red and report it; do not claim final full gate green.

## Closed

Wontfix: seen once (2026-11-10 full gate), never reproduced: the isolated replay passed, and 10 more runs passed at idle, 5:1 and 16:1 CPU load (2026-12-04). Cause unproven. Reopen if the red shows again; the assertion stays as it is.
