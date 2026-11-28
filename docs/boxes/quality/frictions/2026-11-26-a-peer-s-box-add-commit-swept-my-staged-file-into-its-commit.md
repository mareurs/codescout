---
kind: entry
status: fixed-verified
title: a peer's box add commit swept my staged file into its commit
tags:
- shared-checkout
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:a5f8cd5e-dfe7-4626-ba3f-9266eec239a6'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: a5f8cd5e-dfe7-4626-ba3f-9266eec239a6
severity: low
status_since: 2026-11-28
tool: box add
---

I staged src/tools/semantic/semantic_search.rs with git add, read the staged diff, and ran git commit by pathspec in a separate call about a minute later. Another session's box add commit, b021ad53c (docs(trackers): open-issue-work-queue: add filed 1 entry, trailer Codescout-Box-Run), had already taken my 21 staged lines. My own git commit then found nothing to commit and printed no error. Expected: the foreign-index guard (refuse an index commit carrying another session's staged paths) stops a commit that carries a path another session staged; here the box add commit took it with no refusal. Evidence: git show --stat b021ad53c lists only src/tools/semantic/semantic_search.rs, 21 insertions, none of the box entry's own file. Cause not examined: I did not read how the box add commit stages.

## Now

The original commit shows the peer's Rust tree under the box's subject and nonce. UTC usage rows 463744 and 463745 show the [[2026-11-26-bl-5-librarian-split-tracker-design-so-its-guidance-arrives:BL-5]] box add returning error while the peer's pathspec commit overlapped it. Reproduced with a temporary `prepare-commit-msg` barrier: each process saw only its own paths in its index. The peer landed its own tree with the box message from the shared `.git/COMMIT_EDITMSG`; the box exited 1 and left its entry uncommitted. The reproduction and the remaining fix are in [[2026-11-27-concurrent-box-and-pathspec-commits-share-commit-editmsg-and]].

## Closed

Fixed by 7019f9d82: box commits build their commit with commit-tree from a private index and message file, so a peer's staged file is not swept in (commit.rs:422-450; bug 2026-11-27-concurrent-box-and-pathspec-commits-share-commit-editmsg-and is fixed).
