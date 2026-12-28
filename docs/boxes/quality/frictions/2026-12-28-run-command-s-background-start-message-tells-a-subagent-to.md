---
kind: entry
status: inbox
title: run_command's background start message tells a subagent to end its turn, though no wake reaches it
created: 2026-12-28
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-12-28 inbox created codescout:f7cf2525-3013-4b43-8607-a939746fc0f4'
session: f7cf2525-3013-4b43-8607-a939746fc0f4
severity: low
status_since: 2026-12-28
tool: run_command
---

**What:** the start hint in `spawn_background_command` (`src/tools/run_command/inner.rs`) is one text for every caller: "If the codescout-companion hook is active, end your turn: a wake message arrives when the job ends." A subagent gets no wake. The companion's subagent text says the opposite: run a long command in the foreground, do not start it in the background and poll.

**Seen:** read in the source on 2026-12-28; no caller branch. In the usage journals of two projects, 2026-12-21..26, 145 foreground waits of 5 s or more by subagents followed a `run_in_background` start by the same subagent (matched by handle, file or process pattern).

**Not measured:** whether the hint causes this.

**Idea, not decided:** at a subagent's background start, say to run the command in the foreground.
