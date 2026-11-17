---
id: '8d0adef5ebe01b78'
kind: bug
status: open
title: 'BUG: in a worktree session, doc(find) lists the main checkout''s ids and doc(update) with those ids writes to the worktree''s copy under a new id'
owners:
- marius
tags:
- cluster/value-correct-in-a-frame-its-name-does-not-state
- worktree
- librarian
opened: 2026-11-17
severity: medium
unverified: Root cause not read. Seen in one session on one build. Whether the update is meant to resolve an id through the worktree's shadow row was not established.
---

# BUG: in a worktree session, doc(find) lists the main checkout's ids and doc(update) with those ids writes to the worktree's copy under a new id

## Summary

With a git worktree as the active project, `doc(action="find")` returned rows whose `abs_path` is in the main checkout and whose ids are the main checkout's. `doc(action="update", id=<that id>)` then answered with a different id and changed the file in the worktree, not the file in the main checkout. The caller is told neither. Seen 19 times in a row on 2026-11-17, on build `60382d8d6`.

## Class fit

A row is listed under the main checkout's path and id, and the write that follows resolves the same id to a different row, the worktree's twin. The identifier names one document in the read and another in the write, so the id is correct in one frame and published under a name that states another.

## Symptom (Effect)

Active project: `.worktrees/albert-fixes-20261117` (a worktree of this repository, on a branch ahead of `experiments`).

```
doc(action="find", filter={"rel_path": {"contains": "ledgers/albert-feedback/2026-11-17-"}})
-> id "10db2ff7c2691177", abs_path "<main checkout>/docs/trackers/ledgers/albert-feedback/2026-11-17-tree-answers-…md"
doc(action="update", id="10db2ff7c2691177", patch={body_edits: [...]})
-> {"id": "0054e60b17e23378", "updated": true}          (a different id; no "wrote_to")
git status in the main checkout: unchanged
git status in the worktree: the same file is modified
```

The same happened for 10 bug files (ids from an earlier `find`) and 9 ledger entries. In the main-checkout session the same call answered with the same id and a `wrote_to` field.

## Reproduction

19/19 on `60382d8d6` in one session. Not tried with a fresh checkout or with another repository.

## Environment

Linux, Claude Code, the codescout repository, an active project that is a git worktree (`topology: inherited`, no `.codescout/workspace.toml`).

## Root cause

Not investigated. A worktree has shadow rows of the main rows with their own ids (an id is the hash of the absolute path), and `merge_worktree` reconciles them. Whether `update` resolves an id through the shadow row by design is not established. The listing and the write disagree about which row the id names.

## Evidence

- The 19 update answers, each with an id that differs from the id passed.
- `git status` in both checkouts after the calls: all 19 files modified in the worktree, none in the main checkout.
- Related: `docs/issues/2026-11-17-find-more-in-scope-undercounts-by-the-main-twins-before-the-offset-in-a-worktree-session.md`, `docs/issues/2026-11-17-find-hints-hidden-archived-more-in-repo-and-more-in-umbrella-still-count-main-twins-in-a-worktree-session.md`, and the memory `worktree-merge-catalog-reconciliation`.

## Hypotheses tried

None.

## Workarounds

Compare the id in the answer with the id passed. After a doc write in a worktree session, run `git status` in the checkout you meant to change. Or activate the main checkout before writing, and write there.

## Resume

Make the listing and the write agree: either list the worktree's own rows in a worktree session, or answer an update with the id and the `abs_path` of the row that it changed. A write whose target is another row than the one listed should say so. Add a test with a worktree that holds a modified twin of a main row.

## References

- Found while updating the albert-feedback trackers on 2026-11-17 (ledger `albert-feedback`).
