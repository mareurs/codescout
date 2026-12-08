---
id: f5264c997974a7fd
kind: bug
status: wontfix
title: Hint pilot grader can report success when acceptance tests did not run
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-04
owner: marius
severity: high
---

# BUG: Hint pilot grader accepts zero executed acceptance tests

## Summary
The initial uncommitted grader trusted Cargo exit code alone. A valid Cargo invocation selecting no tests exits zero, so an incorrect filter could falsely count an unsuccessful repair as accepted. Found before paid calls.

## Class fit
Unclassified research-instrument measurement defect. A successful test process is used as a proxy for execution of required assertions. It differs from assertion-coverage gaps because the target tests may never execute at all.

## Symptom (Effect)
Reviewer changed the test filter to a nonexistent name in a private copy. The initial eight-test controller suite stayed green: one of four surviving mutations among eight applied candidates.

## Reproduction
Applied-mutation results and source snapshot: /tmp/hfa-review-j9qna2u3/results.json. Research branch research/fixed-acceptance-population-20261101, tools/hint_authority_pilot/prepare.py grade(), new and uncommitted.

## Environment
Linux, Python 3.14, offline pinned Cargo Docker image. No model calls or credential access needed.

## Root cause
Initial grade() assigned subprocess.returncode directly as the functional outcome and did not require an execution witness for both hidden acceptance tests. Measured 2026-11-04 by independent private-copy mutation; the initial unit suite did not detect the changed filter.

## Evidence
Full functional v2 controls independently produced baseline exit101 (behavioral assertions fail) and reference-positive exit0 with two executed acceptance tests. That distinguishes this particular correct filter, but did not guard a future wrong filter.

## Fix
In progress: require exact acceptance-test execution names and passing counts, and run relevant existing chunk/indexer regression tests. Pending applied mutation verification on final grader.

## Tests added
Pending the acceptance execution-witness test and final independent mutation recheck.

## Fix commit
None yet; isolated research worktree only.

## Triage (2026-12-08)

The original hint-authority pilot is retired on `experiments`. The archived study retains the original frozen controller and its follow-up qualification work. Keep this report as evidence for any future replay of that study.
