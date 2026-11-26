---
kind: entry
status: open
title: 'A ledger entry that cites a dead artifact id: fence it to keep the record, or map it to a key to make a pointer'
created: 2026-11-26
entry_kind: lesson
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**What happened (E7b-3 Task 7):** five entries of `open-issue-work-queue` had a `**Bug:**` line with an artifact id whose file had moved or been archived. The commit guard `dead-artifact-ids` refused the commit, and the box left the entry in the working tree. The guard offers two remedies and says that the wrong one destroys the record: repoint a stale citation to a `[[key]]`, or fence a deliberate mention.

**What I did:** a `dead` map in `ledger-to-box.py` fences the id in a block, so the entry keeps its value verbatim. That keeps the record and loses the pointer.

**Rule:** decide before `apply`. If the id should still point somewhere, map it to the key of the target first. If the record only has to be faithful, fence it. Residual: map the five fenced ids to bug keys in the box `bugs`.
