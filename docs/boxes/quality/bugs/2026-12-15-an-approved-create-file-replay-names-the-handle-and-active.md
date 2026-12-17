---
kind: entry
status: fixed
title: An approved create_file replay names the handle and active checkout instead of the written file
anchors:
- src/tools/create_file.rs sha256:169e2f404f57bd810f6a62fa63fb88074c96359f03d0b3b5095857a162b9f241
closed: 2026-12-17
created: 2026-12-15
entry_kind: bug
log:
- '2026-12-15 open created codescout:anonymous'
- '2026-12-15 open -> landed codescout:anonymous'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

## Summary

A successful `create_file(path="@ack_…")` replay wrote the approved external file but returned the handle as `rel_path` and the active checkout as `wrote_to` in a worktree-bearing repository.

## Reproduction and cause

On `96594fdda`, `tools::core::tests::create_file_ack_replay_names_the_file_it_wrote` verified the written bytes and then failed on the missing `abs_path`. The MCP response annotators used the pre-replay path and active root. The write itself had already resolved the handle and reached the approved destination.

## Fix and verification

`create_file` now returns the resolved destination after a successful replay. The response annotators preserve a tool-supplied path and omit the checkout annotation for an explicitly external destination. The regression checks the written bytes, `abs_path`, and the absence of the two misleading fields. The targeted library run passed 174 tests. Integration verification is pending.

Source friction: `quality/frictions/2026-12-14-create-file-path-ack-answers-wrote-to-project-root-and-rel`.

## Fix provenance

- **SHA:** `c37ce02c9bb32571d9ac1787718797e6b9b7ab81` (`fix/create-file-ack-destination`)
- **patch-id:** `b2d90beeb5141591eb30f7184e4dc1c1f45e0a6c`

## Closed

Verified 2026-12-17 on HEAD 0fb7ddf6d: patch of c37ce02c9 is in HEAD; tools::core::tests::create_file_ack_replay_names_the_file_it_wrote passes in a full nextest --lib run (13210 passed).
