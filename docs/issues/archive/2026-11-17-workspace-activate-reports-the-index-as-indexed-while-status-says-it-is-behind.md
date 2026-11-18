---
id: eb8939872c373109
kind: bug
status: fixed
title: 'BUG: workspace(activate) reports the index as "indexed" while workspace(status) says it is behind HEAD'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
- albert-feedback
- workspace
closed: 2026-11-18
opened: 2026-11-17
severity: low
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

`workspace(action="activate")` built its `index` field inline from one fact, whether an index exists (`has_index`), and never read the git sync state that `workspace(action="status")` reads. So it could only answer `indexed` or `not_indexed`. The fix moves the field into `activation_index()` (`src/tools/config/activation_index.rs`), which takes the same `git_sync_status` payload as `status` and copies `status`, `behind_commits`, `last_indexed_commit` and `head_commit` from it.

## Evidence

- The three responses above, 2026-11-17.
- Related, not the same: `docs/issues/2026-11-04-semantic-bootstrap-disagrees-with-queryable-index.md` (a bootstrap that says "not built" while the index is queryable).

## Hypotheses tried

None.

## Workarounds

Call `workspace(action="status")` after activate when the index state matters.

## Resume

Done. Closed after live verification, 2026-11-18, on a server built from the fix: `activate` and `status` both returned `behind`, `behind_commits: 1`, `last_indexed_commit: ffd4bcec`, `head_commit: 8e4b0dac`, called back to back with no commit between.

## Fix provenance

- **SHA:** `c97d074f9` (`experiments`)
- **patch-id:** `048c2a357b63`

## Tests added

`src/tools/config/activation_index.rs`: 5 unit tests, among them `activation_and_status_use_the_same_word_for_the_same_git_sync`, which compares the activate field with `index_envelope` from `status` for the same git sync input. Gate green on `experiments` at `8e4b0dac` (11400/11400 and 11498/11498).

## References

- Ledger entry `2026-11-17-workspace-activate-reports-the-index-as-indexed-while` in `docs/trackers/ledgers/albert-feedback/`.
