---
id: '870623b7243ebaae'
kind: bug
status: wontfix
title: Hint pilot regression witness misreads counts ending in zero
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-04
owner: marius
severity: low
unverified: Conservative rejection only; no acceptance bypass. Current pilot proceeds only if exact positive controls pass.
---

# BUG: Hint pilot regression witness misreads counts ending in zero

## Summary
The research grader's regression-output predicate rejects the substring `0 passed;`, which is also present in `10 passed;` or `20 passed;`. This can conservatively reject an otherwise passing nonzero regression suite. It cannot falsely accept zero tests.

## Class fit
Unclassified research-parser bug: substring presence is used where a structured numeric count is required. Unlike the acceptance-zero-tests issue, this failure creates a false rejection rather than false acceptance.

## Symptom (Effect)
Reviewer found `'0 passed;' in '10 passed;'` is true in Python. Source: tools/hint_authority_pilot/prepare.py grade(), isolated research worktree. Not yet observed against an actual suite ending in zero.

## Reproduction
Evaluate that literal substring predicate. The required acceptance-test witness uses exact two test names and `2 passed; 0 failed;` and is unaffected.

## Environment
Python 3.14, research/fixed-acceptance-population-20261101, uncommitted pilot code.

## Root cause
Inferred from the read predicate and reproduced on literal output: missing count boundary in the regression result check.

## Evidence
Independent final review: /tmp/hfa-review-final-20261104.md. Accepted controller fingerprint ff2eeebee1c33db32f1795edec47a4aa848de4e5453c5299007de88da2c4c5b4. Final positive controls must pass before launch, so a current-population false rejection blocks launch.

## Fix
Pending a structured Cargo result parser. Keep this known conservative predicate fixed for the frozen diagnostic campaign; never silently loosen its witness after seeing model outcomes.

## Tests added
None yet; parked low-severity false-negative issue.

## Fix commit
None.

## Triage (2026-12-08)

The original hint-authority pilot is retired on `experiments`. The archived study retains the original frozen controller and its follow-up qualification work. Keep this report as evidence for any future replay of that study.
