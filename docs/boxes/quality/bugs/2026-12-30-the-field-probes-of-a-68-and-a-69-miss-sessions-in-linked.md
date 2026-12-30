---
kind: entry
status: taken
title: The field probes of A-68 and A-69 miss sessions in linked worktrees, and A-68 counts a write as a read
anchors:
- scripts/probe_law1_field_use.py sha256:183c976819af5ad4c56c4e90abe1a81f53c5522a6afeb15a393c3dd713b8da4a
- scripts/probe_law45_field_use.py sha256:8f2bda294c387b09800eb9bc6b2bc4a8e7833b1438284dc77d487de4420202be
claimed_by: a68-a69-field-probes-and-verdict
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
- '2026-12-30 open -> taken codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-30 edited:claimed_by codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
severity: med
status_since: 2026-12-30
---

## Summary
`scripts/probe_law1_field_use.py` and `scripts/probe_law45_field_use.py` read only the transcript folder of the main checkout. Sessions that start in a linked worktree have their own folder and are not counted. The first probe also counts `cat > file.py <<E`, a write, as a shell read.

## Evidence
2026-12-16 to 2026-12-30: worktree sessions hold 2,676 source reads (58 sessions). The probe counts 2,580 (32 sessions with a read), so it leaves out about half. At least 284 of the 2,580 calls are writes. Both scripts build their file list with one glob on one folder.

## Fix to try
Read the folders of the linked worktrees too, as a separate row, so that a new number still compares with an old one. Drop a reader whose text goes to a file (`>`, `>>`, `sed -i`). The regex is in the `score_ab.py` attached to A-78.

## Done when
A test holds a session of a linked worktree and a `cat > file` call, and both probes count them right. A-68 is closed, so its pre-registered rule no longer pins the script. The verdict of A-69 is due since 2026-12-30: give it both numbers, with and without worktree sessions.
