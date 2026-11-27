---
kind: entry
status: open
title: Concurrent box and pathspec commits share COMMIT_EDITMSG and can swap commit metadata
anchors:
- src/cli/boxes/commit.rs#commit_with sha256:bb3a35d6b6d310ef08bb27d76b4e66f6e845f02e51c6953dfae96749b955446e
created: 2026-11-27
entry_kind: bug
log:
- '2026-11-27 open created codescout:anonymous'
severity: medium
status_since: 2026-11-27
---

## Summary

A `box add` auto-commit and a concurrent pathspec commit in the same checkout can share a commit message while correctly using different indexes. A peer's commit can land with the box subject, entry list and `Codescout-Box-Run` trailer while the box entry remains uncommitted.

## Symptom

Commit `b021ad53c` on experiments titled `docs(trackers): open-issue-work-queue: add filed 1 entry` changed only `src/tools/semantic/semantic_search.rs`. Stable patch ID `ece9d70df50dff2ba3d15a781f6d9de947159e90`. The intended queue entry was absent from that commit.

## Reproduction

Investigated from experiments at `cc62dea6e79ac6db986e580f4d9427bd31016cc6`; reproduced in a temporary checkout with the installed codescout 0.15.0 and Git 2.56.1. The temporary base was `854224232ade2764b689b0957593857654f0c74b`.

1. Create a temporary Git repository, opt into the derived index with the committed ignore pattern `/.codescout/derived.db*`, and add an empty collection with `commit: new-entries`. Commit a base `peer.txt`, then edit and stage it.
2. Install a temporary `prepare-commit-msg` hook. Per process role, record `git diff --cached --name-only` and a copy of the file in the hook's first argument. Write a ready marker and block until that role's release marker appears.
3. Start `git commit -qm 'Peer message' -- peer.txt` and await its hook. Start `codescout box test/notes add --title 'Box message' --kind note --text body -` with a body on stdin and await its hook.
4. Release the peer first. It exits 0. The new commit changes `peer.txt` and carries the box subject and nonce. Release the box process. It exits 1 with a moved HEAD diagnostic, and its entry remains in the working tree.

## Root cause

`commit_with` in `src/cli/boxes/commit.rs` sets a private `GIT_INDEX_FILE` and invokes `git commit -m`. In the reproduction, the peer hook saw only `peer.txt` and the box hook saw only the new entry. The peer hook saved `Peer message`; after the box hook ran, the peer read the box message from the shared `.git/COMMIT_EDITMSG` and used it with its own tree. Separate indexes isolate the trees; the message file is per checkout.

The observed collision also means a nonce in the message alone cannot establish ownership. `land` in the same file looks up the nonce and compares the parent. The reproduction exercised a failed box invocation before `land`; it did not exercise a false `land` match.

## Evidence

- Historical control: the preceding queue commits `7e44b4f98` and `8386aaa49` each contain their own queue entry. The reflog records `b021ad53c` as a normal commit, with no intervening amend.
- Local `.codescout/usage.db` on 2026-11-26 UTC: row 463744 is the BL-5 box add, exit 1, with start 00:03:09.551 and end 00:03:12.185. Row 463745 is the peer's pathspec commit, with start 00:03:11.210. Its capture starts with `git log` showing `b021ad53c`, and its stderr lists the commit hooks as passed. The row's shell command continues afterwards, so its overall exit is not the Git commit's exit. Both rows precede the historical frictions report.
- Scratch reproduction landed `567b3f8b4e5ec907a1f2a3ad2fe7d508c49ca105` with only `peer.txt` and the box trailer. Box stderr: `fatal: cannot lock ref 'HEAD': is at 567b3f8b4e5ec907a1f2a3ad2fe7d508c49ca105 but expected 854224232ade2764b689b0957593857654f0c74b`. Sequential control with a peer file already staged committed only the box entry and left the peer file staged.
- Friction: [[2026-11-26-a-peer-s-box-add-commit-swept-my-staged-file-into-its-commit]].

## Fix

Open. A fix needs to keep the message and tree paired when a normal same-checkout pathspec commit runs concurrently. Preserve the repository's commit hooks, including refusal and identity behavior.

## Tests added

The temporary hook-barrier reproduction above was run. No regression test was added yet.

## Resume

Turn the hook-barrier reproduction into a regression test. Check both commits' messages, the nonce, the exact trees and the entry's final state. Assess how to isolate the commit-message path while preserving normal hooks. Validate the recorded tree when using a nonce as evidence of ownership, including the auto-commit and flush paths.
