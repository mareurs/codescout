---
kind: entry
status: current
title: A session reads the text of its opening guide, whole, short or as a reminder
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
reader: every session; a subagent; a conversation after a server restart
status_since: 2026-12-13
anchors:
- src/prompts/guides/project-activation-bootstrap.md sha256:2f31b732372b0714f8c7f3dece47d79e62077addbb0b5fdeb03333583d7ed7ce
- src/prompts/guides/project-activation-bootstrap-subagent.md sha256:99c44994776513ff7a6d8cdd60667b36552694e4082e8057feaabc3c333b70ed
- src/prompts/guides/project-activation-bootstrap-reminder.md sha256:462599bd89100a77efd4cd7b13a1c948c4e5367934694afdbc5a0854f84b1fbc
---

**When:** on the first tool call of a session, subagent or restarted conversation; the delivery is [[2026-12-13-every-session-reads-an-opening-guide-in-the-trailing-block]].
**Fed by:** nothing at run time: the three files are static, compiled in with `include_str!` (`src/prompts/mod.rs:740-752`; the whole guide in `topic_body`, `:764-765`). Nothing at run time fills them: the memory topics a session sees come from the status block, not from this text.
**Holds / Must not hold:** the whole guide (`project-activation-bootstrap.md`) holds the order to load memories, the box pointers, the long-task rule, the reconnaissance rule and the verify rule. The subagent file holds one orientation and the verify rule, and its line 3 assumes the subagent already received an EXPLORATION PROTOCOL at start; which part gives it is not checked in this entry. The reminder holds the first step (`memory(action="list")`) and the recon rule. Must stay short in the subagent and reminder forms: both ship in place of the whole guide, on a path that must cost little.
