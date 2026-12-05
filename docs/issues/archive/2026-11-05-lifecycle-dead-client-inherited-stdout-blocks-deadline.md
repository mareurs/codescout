---
id: '7e757ef79f426f29'
kind: bug
status: fixed
title: Lifecycle deadline waits on inherited stdout after the client process dies
tags:
- cluster/unclassified
closed: 2026-11-05
opened: 2026-11-05
owner: marius
related:
- bf167b83c0166a24
severity: high
---

# BUG: Lifecycle deadline waits on inherited stdout after client death

## Summary

The controller's deadline does not bound return when the client has exited and a child retains stdout. Cleanup skips signalling the process group because its leader exited, then blocks closing the pipe used by the reader thread.

## Class fit

Unclassified pending taxonomy reconciliation: cleanup treats leader liveness as process-group liveness, leaving an inherited pipe live. Unlike a missing job record, the failure prevents caller-owned worker cleanup from being reached promptly.

## Symptom (Effect)

A timeout of 0.15 seconds returns only after a two-second child exits. An indefinitely running child can keep the same close blocked indefinitely.

## Reproduction

Run `python3 -B /tmp/lifecycle-review-20261105/reproduce_deadline.py`. The client spawns a Python child sleeping two seconds with inherited stdout, then exits 1. Observed elapsed 2.06031097099185 seconds for timeout_s=0.15. Receipt eventually reports incomplete with lifecycle deadline exceeded.

## Environment

2026-11-05; uncommitted research worktree tools/agent_lifecycle/session.py, base 083d95a8b28e55fc3ad5a11caf7cc9b40969bd60. Private /tmp source copy; offline Python subprocesses only.

## Root cause

`run_session` lines 156-161 only calls killpg if proc.poll() is None. Lines 164-165 then call proc.stdout.close while feed holds the buffered reader waiting for EOF from a living descendant. Closing the same buffered stream waits for that reader.

## Evidence

Private executable reproducer /tmp/lifecycle-review-20261105/reproduce_deadline.py. Tool output measured 2.06031097099185 seconds against configured 0.15 seconds.

## Hypotheses tried

Used an exited leader and a bounded two-second child so the probe itself cannot leak a long-running process.

## Fix

Removed the buffered reader thread in favor of nonblocking os.read plus select. Cleanup terminates the isolated launch process group even after its leader exits, so descendants cannot keep a blocking close alive. Research commit f89af31e371268944b4e5e920f27a591bfe7bf75 on research/fixed-acceptance-population-20261101; stable patch-id b6635eb237a411a4bc62a3184794683a694a15a2. Full worktree gate exited0 (all five lanes0), lifecycle18/18 and native offline controls3/3. Not integrated into experiments or the legacy paid launcher.

## Tests added

DeadlineTests.test_dead_leader_with_descendant_stdout_does_not_block_cleanup observed RED at2.054s for0.15s configured timeout, then GREEN with the bounded-return assertion (less than0.8s). The real subprocess launches an inherited-stdout descendant before its leader exits.

## Workarounds

External enclosing process timeout; not implemented in this controller.

## Resume

No remaining work on this pipe/deadline defect. Production composition remains tracked by [[2026-11-04-hint-worker-turn-exit-masks-pending-verification]]; keep this unarchived until verification on experiments.

## References

Plan [[2026-11-05-agent-background-continuation]]; lifecycle issue [[2026-11-04-hint-worker-turn-exit-masks-pending-verification]].


## Fix provenance

- **SHA:** `f89af31e371268944b4e5e920f27a591bfe7bf75` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `b6635eb237a411a4bc62a3184794683a694a15a2`

Verified in the research worktree. Do not archive as an experiments fix until integrated and verified there.
