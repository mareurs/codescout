---
id: '4ff8db800a4c8c93'
kind: bug
status: open
title: 'BUG: tree answers "(empty directory)" for a missing path, a file, max_depth=0 and limit=0'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
- albert-feedback
- tree
opened: 2026-11-17
severity: high
---

# BUG: tree answers "(empty directory)" for a missing path, a file, max_depth=0 and limit=0

## Summary

`tree` prints the same line, `(empty directory)`, when the path does not exist, when the path is a file, when `max_depth=0` and when `limit=0`. The answer has the shape of a right answer and is wrong. `symbols` and `read_file` name the nearest existing directory for a missing path. Reported by Albert (finding A-005, batch `albert-feedback-2026-11-part2`).

## Class fit

"(empty directory)" is true for a directory with no entries. `tree` publishes it for four other conditions, so a value that is correct in one frame (an empty directory) is published under a name that states another (no such path, a file, a zero bound).

## Symptom (Effect)

```
tree(path="src/this/does/not/exist")  -> (empty directory)
tree(path="src/main.rs")              -> (empty directory)
tree(path="src", max_depth=0)         -> (empty directory)
tree(path="src", limit=0)             -> (empty directory)
```

Control: `tree(path="src", max_depth=1)` lists 38 entries.

## Reproduction

4/4 on build `325a43f86` (2026-11-17, clean server, home project, no setup). Albert: 4/4 on `afac1bb72`.

## Environment

Linux, Claude Code, the codescout repository. Server build `325a43f86`, 8 commits behind HEAD `331d23d45`.

## Root cause

Not investigated. The renderer in `src/tools/tree.rs` (lines 405 to 417) returns `"(empty directory)"` when the `entries` array is empty or holds no strings, so the four inputs reach it with an empty list. Whether the tool validates the path before it lists was not read.

## Evidence

- The four calls above, run by hand on 2026-11-17.
- `src/tools/tree.rs` lines 410 and 415.
- Albert searched `docs/issues/` and `docs/trackers/frictions/`: no record. Related friction: `docs/trackers/frictions/path-not-found-errors-name-no-existing-neighbour.md`.

## Hypotheses tried

None.

## Workarounds

Check the path with `symbols` or `read_file`, which name the nearest existing directory.

## Resume

Missing path: a `RecoverableError` that names the nearest existing directory. File path: say that it is a file. `max_depth=0` and `limit=0`: refuse, or print `0 entries shown of N`.

## References

- Ledger entry `2026-11-17-tree-answers-empty-directory-for-a-missing-path-a-file-max` in `docs/trackers/ledgers/albert-feedback/`.
- `src/tools/tree.rs`.
