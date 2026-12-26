---
kind: entry
status: open
title: The root view marks a scratch entry promoted although its target ledger is not committed, so a clone never gets it
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
severity: med
status_since: 2026-12-26
---

**Summary:** when the target ledger does not exist yet, a bare `codescout box` makes it, files the open entry of a gone session there, and marks the scratch entry `promoted`. The commit step then refuses, because the new `readme.md` is untracked. The entry stays an uncommitted file. Nothing retries: the source is already terminal.

**Measured (2026-12-26, binary built from `fe69eba8d` on `feat/promote-ruling`, copies of four kept states of claude-plugins `tests/acceptance/scratch-pointer/loop.py`: Rs3, Rs4, Fs1, Fs3, an open `ruling` each):**
- one bare `box`, then a clone: promoted 4 of 4, in the clone 0 of 4. Three bare calls: still 0 of 4;
- one bare `box`, then the commit command that it prints on stderr ("not committed: ... commit it first, with its entries: git add ..."): 4 of 4;
- ledger committed first, then one bare `box`: 4 of 4.

**Scope:** measured for `ruling` only, on an unmerged branch. By reading, `question` takes the same path on `experiments` (same target, the root ledger). `friction` and `residual` are promoted only where their target exists, so they meet it only while that ledger's readme is uncommitted. Neither was run.

**Cause:** the rule of [[2026-11-27-commit-new-entries-commits-an-entry-while-its-collection]] (fix `5ae388cfc`) is right for `add`, where the agent that ran the verb reads the refusal. In the automatic step (`PromoteStep`, `src/cli/boxes/scratch.rs`) the writer is gone, and the agent that ran `codescout box` only wanted to look.

**Fix (proposal, not decided):** the automatic step leaves the entry open and names the cause while the ledger's readme is not committed; the next root view after the commit promotes it. Alternative: the step commits the readme that it made itself. This changes a recorded rule, so it needs the operator's yes first.

**Test to add:** a repository with no root ledger and a gone session with one open `question`: after the root view the entry is either in HEAD or still open in scratch.
