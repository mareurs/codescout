---
id: e9ecec0dff22bf01
kind: bug
status: wontfix
title: Execution-profile tests do not discriminate five integrity guards
tags:
- cluster/assertion-satisfiable-by-accident
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-09
---

## Finding

Independent review applied six concrete mutations to a frozen copy of the execution-profile implementation. Twelve selected profile tests ran without skips for each valid mutant. One actor-profile override mutant was killed; five survived: runtime environment equality, receipt raw worker identity, raw inspection hash binding, cleanup ownership check, and anonymous-volume absence predicate. These are observed regression-test gaps; no corresponding production misbehavior has been established.

## Class fit

The assertions accept the intended implementation and five implementations with integrity checks removed. This fits assertion-satisfiable-by-accident because green does not discriminate those broken worlds. Unlike a vacuous single assertion, this finding spans distinct runtime, receipt and cleanup boundaries; the production checks themselves remain present.

## Evidence

Reviewer scratch: /tmp/execution-profile-review-20261109. Baseline: 12 passing selected tests. Initial round: six applied, one killed, five survived, zero invalid. An earlier runner import misconfiguration is retained separately and excluded. Edge probes written after observing the survivors: original five pass; each exact surviving mutant produces one matching failure, no errors or skips.

## Next verification

Five equivalent confirmed regressions were integrated. Final isolated snapshot baseline17/17 passes; the same six exact original mutants each fail one of17 tests. Two explicit test-inventory call-site mutants each fail two subcases in their2-test suite. All8 applied final candidates killed,0 survivors,0 invalid,0 errors/skips. All eight restored copies passed (M1–M6 each17 tests; M7/M8 each2),0 errors/skips/failures. Reviewer final source hashes match the parent snapshot; scoped approval complete. Parent full suite156 discovered,154 pass,2 explicit native skips,81.559s. No production guards were removed; local work is uncommitted. Evidence and limitations are in the [real-project report](../trackers/effort-steering/reports/2026-11-09-real-project-execution-profiles.md).

## Ownership

Session: codex:01a15ca9-f939-7603-acb5-01c6b02f68e2. Worktree: /home/marius/.codex/worktrees/cf66/codescout. Current work is uncommitted; no fix commit yet.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
