---
kind: entry
status: current
title: A session reads the text of its opening guide, whole, short or as a reminder
anchors:
- src/prompts/guides/project-activation-bootstrap.md sha256:304b0309e0136e43e673b33a563a94439f3fa67fab2e9c432ab92d26712ab905
- src/prompts/guides/project-activation-bootstrap-subagent.md sha256:bae11dfc70ecb43fdb5731a77975cff51de22359f2b45a94c713b5009f9fbaa2
- src/prompts/guides/project-activation-bootstrap-reminder.md sha256:0cbc13ae3ff7788f9b690ffcdbeaa8ed504892e45bfde55ec9a2e208552e91a3
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
reader: every session; a subagent; a conversation after a server restart
status_since: 2026-12-13
---

**When:** on the first tool call of a session, subagent or restarted conversation; the delivery is [[2026-12-13-every-session-reads-an-opening-guide-in-the-trailing-block]].
**Fed by:** nothing at run time: the three files are static, compiled in with `include_str!` (`src/prompts/mod.rs:740-752`; the whole guide in `topic_body`, `:764-765`). Nothing at run time fills them: the memory topics a session sees come from the status block, not from this text.
**Holds / Must not hold:** the whole guide (`project-activation-bootstrap.md`) holds the order to load memories, the box pointers, the long-task rule, the reconnaissance rule and the verify rule. The subagent file holds one orientation and the verify rule, and its orientation sentence assumes the subagent already received an EXPLORATION PROTOCOL at start; which part gives it is not checked in this entry. The reminder holds the first step (`memory(action="list")`) and the recon rule. Must stay short in the subagent and reminder forms: both ship in place of the whole guide, on a path that must cost little.

## Reaffirmed

2026-12-13: re-hashed: @seg markers added, text unchanged
