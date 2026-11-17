---
id: bf31b0b1d4bdd92d
kind: bug
status: fixed
title: index(status) 0/0 note explains the initial build and the force re-embed but not the incremental catch-up
tags:
- cluster/hint-composed-without-the-request
closed: 2026-11-17
opened: 2026-11-17
owner: marius
related:
- '2026-11-17-an-incremental-index-build-gives-no-sense-of-how-much-work'
severity: low
---

# BUG: index(status) 0/0 note explains the initial build and the force re-embed but not the incremental catch-up

## Summary

During a default `index(action="build")` on a checkout 662 commits behind, `index(action="status")` returned `done: 0, total: 0, eta_secs: null`. Its `note` told the reader how `chunk_count` behaves for an initial build and for a force re-embed. It said nothing about an incremental catch-up, the most common case after a pull or branch switch. The user could not tell whether the whole index was rebuilding or how long it would take. Reported by Albert, ledger entry `2026-11-17-an-incremental-index-build-gives-no-sense-of-how-much-work`.

## Class fit

The note is composed from the response shape (`done == 0 && total == 0`) and not from the kind of build that was requested. It therefore describes two build kinds and stays silent on the third, so the reader gets an explanation for a case that is not theirs. That is the trait of this class: a hint built from what came back, not from what was asked. It differs from the class's other members because the text is mostly right, and only one scenario is missing.

## Symptom (Effect)

`indexing.note` says `chunk_count` climbs from 0 (initial build) or stays stable (force re-embed). During an incremental build `chunk_count` moves by a small amount (114,898 to 117,458 in 8 minutes) and neither description fits.

## Reproduction

1. Switch a checkout so the index is many commits behind HEAD.
2. Run `index(action="build")` without `force`.
3. Poll `index(action="status")`: `0/0`, `eta_secs: null`, and a note that names two other scenarios.

## Environment

Build `afac1bb72`, Claude Code 2.1.325. Source: Albert's field feedback.

## Root cause

`IndexStatus::call` in `src/tools/semantic/index.rs` builds the note for the whole 0/0 state. Project-scope builds (`sync_project`) never stream per-file progress, so `total` stays 0 for every build kind. The note text was written when only two build kinds were known.

## Evidence

Albert's two status responses, kept by him. The note text is in the source at the place named above.

## Hypotheses tried

N/A. The cause is read directly from the code.

## Fix

The note in `IndexStatus::call` (`src/tools/semantic/index.rs`) now names the third case: on an incremental catch-up (after a pull or a branch switch) `chunk_count` moves only by the changed files, and there is no total.

Not done: a real `total` (the number of files whose hash changed). The build does not hand that count to the agent state, so it needs a change in the sync path. The note is the minimal fix that Albert's report named as its second option.

## Tests added

`tools::semantic::tests::index_status_running_zero_zero_carries_liveness_note` now asserts that the note contains `incremental` and `no total`. It failed before the text change (the note held only the initial-build and force re-embed cases) and passes after. Gate green on 2026-11-17: Python 1842 passed, fmt, clippy, lean and default lanes exit 0.

## Workarounds

Poll `chunk_count` and `file_count` in `index(action="status")`. If they still move, the build is alive.

## Resume

Closed 2026-11-17. Open follow-up, if wanted: report the changed-file count as `total` at build start.

## Fix provenance

- **SHA:** `7440c020f` (`experiments`)
- **patch-id:** `ac3bd64058a2`

## References

- Ledger entry `2026-11-17-an-incremental-index-build-gives-no-sense-of-how-much-work`.
- `docs/issues/archive/2026-06-15-index-status-zero-progress-during-healthy-build.md` (fixed the initial-build case).
