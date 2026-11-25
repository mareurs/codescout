---
kind: entry
status: open
title: A background Claude Code session runs a plan in a named folder, with codescout bound to that folder
created: 2026-11-25
entry_kind: idea
log:
- '2026-11-25 open created codescout:c6dc4459-895d-4837-9962-75038cf4c23d'
source: operator, session c6dc4459, 2026-11-25
status_since: 2026-11-25
when: later
---

**Idea (operator, 2026-11-25).** Give a plan (a prompt) and a folder; a Claude Code session starts in the background, activates codescout on that folder and executes the plan, as a subagent does now. First use: the companion change of the `get_guide` box-first plan, run from the `claude-plugins` repository by a session of its own.

**Why it is not possible today.** The active project belongs to the codescout server process, so one server serves one project at a time. A session that works in another folder must pin `workspace=<abs root>` on every call, and the bootstrap, the opener and the hooks follow the server's active project, not the folder of the caller.

**Order.** (1) Fix the friction filed in `frictions`: a subagent cannot work in a different project. (2) First step: one subagent that works in a different project. (3) Only then the background session with a plan and a folder.

**Open.** Who owns the process (a codescout command, a companion hook, or `claude -p` started by a verb); how the result and the commits come back; whether each such session gets its own MCP server instead of a pin.
