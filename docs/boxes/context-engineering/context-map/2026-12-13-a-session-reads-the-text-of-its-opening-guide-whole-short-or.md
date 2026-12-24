---
kind: entry
status: current
title: A session reads the text of its opening guide, whole, short or as a reminder
anchors:
- src/prompts/guides/project-activation-bootstrap.md sha256:fa1d640af06ddc495e41c7a46ca53d4ee846fdbd45ccb782f00fa4e077bdfc60
- src/prompts/guides/project-activation-bootstrap-subagent.md sha256:351f89beff28e52c561b0311e3210980abee037b05963151fde19d38e7edfe69
- src/prompts/guides/project-activation-bootstrap-reminder.md sha256:4dac43850f68de8c645279c866f550fc2d9c16059a7788aa8be165067805f54e
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: every session; a subagent; a conversation after a server restart
ships: all
status_since: 2026-12-13
---

**When:** on the first tool call of a session, subagent or restarted conversation; the delivery is [[2026-12-13-every-session-reads-an-opening-guide-in-the-trailing-block]].
**Fed by:** nothing at run time: the three files are static, assembled at build time (each `<!-- @box -->` segment takes its text from `docs/boxes/context-engineering/composition/files/<entry-key>/<segment>.md`) and compiled in with `include_str!` from `OUT_DIR` by `assembled!` (`src/prompts/mod.rs`; the whole guide in `topic_body`). Nothing at run time fills them: the memory topics a session sees come from the status block, not from this text.
**Holds / Must not hold:** the whole guide (`project-activation-bootstrap.md`) holds the order to load memories, the box pointers, the long-task rule, the reconnaissance rule and the verify rule. The subagent file holds one orientation and the verify rule, and its orientation sentence assumes the subagent already received an EXPLORATION PROTOCOL at start; which part gives it is not checked in this entry. The reminder holds the first step (`codescout box memories list` when present, plus a separate `memory(action="list")` fallback paragraph so withholding `memory` keeps the reminder) and the recon rule. Must stay short in the subagent and reminder forms: both ship in place of the whole guide, on a path that must cost little.

## Reaffirmed

2026-12-13: re-hashed: @seg markers added, text unchanged

2026-12-13: Re-read after the 6, 1 and 2 segments of the three files moved into the box (Task 8, byte-neutral, every shipped surface diffed equal): the files hash differently because those bodies are now `<!-- @box -->`; the shipped text is unchanged, Fed by now names the assembly.
