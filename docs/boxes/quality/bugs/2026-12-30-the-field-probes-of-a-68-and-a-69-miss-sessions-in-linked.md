---
kind: entry
status: fixed
title: The field probes of A-68 and A-69 miss sessions in linked worktrees, and A-68 counts a write as a read
anchors:
- scripts/probe_law1_field_use.py sha256:183c976819af5ad4c56c4e90abe1a81f53c5522a6afeb15a393c3dd713b8da4a
- scripts/probe_law45_field_use.py sha256:8f2bda294c387b09800eb9bc6b2bc4a8e7833b1438284dc77d487de4420202be
claimed_by: a68-a69-field-probes-and-verdict
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
- '2026-12-30 open -> taken codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-30 edited:claimed_by codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-30 taken -> landed codescout:e58d4e94-4af8-499b-9881-afdad23557fb'
- '2026-12-30 landed -> fixed codescout:e58d4e94-4af8-499b-9881-afdad23557fb'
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

## Fix provenance

- **SHA:** `53a31a0a24e94e15fa1dbbf48cf82fd0b91d7d70` (`a68-a69-field-probes-and-verdict`)
- **patch-id:** `9c0230d547e259a6c0dc271853a1984f1858a713`
- **SHA:** `b4c0be03f759cfc5f086577158fe88bf9f0be03c` (`a68-a69-field-probes-and-verdict`)
- **patch-id:** `a736e1d5e0423456e7604dcbe51e1e36c0b194be`
- **SHA:** `ed3dece4fac31bfa31d6cdb6c6d77d36d4f396d6` (`a68-a69-field-probes-and-verdict`)
- **patch-id:** `2b933d0b35422831c0d9a379d17a3d7b581254fd`

## Closed

Both probes print a main-checkout table, a linked-worktree table and a total, and `tests/test_field_probes.py` holds a worktree session and `cat >` writes. A review found that quoted separators, comments and heredoc marks hid real reads in the law-1 reader; the second commit reads a command with one lexer. On 2026-12-16 to 2026-12-30 the law-1 main-checkout `shell` row goes from 1,957 (old script) to 1,682. The A-69 numbers, with and without worktree sessions, are in that entry; its verdict waits for 100 markdown reads.
