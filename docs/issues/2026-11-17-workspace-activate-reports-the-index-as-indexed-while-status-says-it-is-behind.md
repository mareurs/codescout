---
id: '6904cd03efa55bbc'
kind: bug
status: open
title: 'BUG: workspace(activate) reports the index as "indexed" while workspace(status) says it is behind HEAD'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
- albert-feedback
- workspace
opened: 2026-11-17
severity: low
unverified: No status call was made at the same moment as the first activate. The behind-by-1 state at activate time rests on the session-start notice.
---

# BUG: workspace(activate) reports the index as "indexed" while workspace(status) says it is behind HEAD

## Summary

`workspace(action="activate")` returns `"index": {"status": "indexed"}` and "Semantic index: Built" for an index that is behind HEAD. `workspace(action="status")` reports `status: "behind"` with `behind_commits`. An agent that reads only the activate response believes the index is current. Reported by Albert (finding A-101, batch `albert-feedback-2026-11-part2`).

## Class fit

"indexed" is correct in the frame "an index exists and is queryable". The activate response publishes it under a name that, for the reader, also states "current". The value is correct in one frame and published under a name that states another.

## Symptom (Effect)

Build `325a43f86`, 2026-11-17: the session-start notice said the index was 1 commit behind HEAD. The first `workspace(activate)` of the session then returned `"index": {"status": "indexed"}`. A later `workspace(status)` returned `status: "behind"`, `behind_commits: 1`, `last_indexed_commit: b89e17c4`, `head_commit: 331d23d4`. A second activate at the end of the session again returned `indexed`.

## Reproduction

Seen 2/2 on `325a43f86`. Caveat: the activate call and the status call were minutes apart, and HEAD moved between them (a commit of this session). The "1 commit behind" at activate time comes from the session-start notice, not from a status call made at that moment. Albert: 1/1 on `afac1bb72`, a `status` and an `activate` minutes apart with no build in between.

## Environment

Linux, Claude Code, server build `325a43f86`.

## Root cause

Not investigated.

## Evidence

- The three responses above, 2026-11-17.
- Related, not the same: `docs/issues/2026-11-04-semantic-bootstrap-disagrees-with-queryable-index.md` (a bootstrap that says "not built" while the index is queryable).

## Hypotheses tried

None.

## Workarounds

Call `workspace(action="status")` after activate when the index state matters.

## Resume

Reuse the status payload's index fields (`status`, `behind_commits`) in the activate response, or say "indexed (N commits behind HEAD)". Add a test that compares the two responses on an index that is behind.

## References

- Ledger entry `2026-11-17-workspace-activate-reports-the-index-as-indexed-while` in `docs/trackers/ledgers/albert-feedback/`.
