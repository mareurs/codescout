---
kind: entry
status: inbox
title: ask_session fork reports its own lost state as the state of the target
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: med
status_since: 2026-11-21
tool: ask_session
---

Observed 2026-11-21 12:36 local, session 150acfa9, 10 ask_session calls in one status sync. Three busy targets (9052a7f8, 65d9443f, 71d13fb6) answered that their implementer subagent "was running when the previous Claude Code process exited" and that its state was lost; five answers said the codescout or session-bridge MCP servers "have just disconnected". Checked: ps shows the three target processes alive with no restart (lstart 2026-11-20 or 12:24 today), and files in their worktrees changed at 12:34 to 12:37, after the as_of of each answer. So the fork described itself (a resumed copy with no MCP and no live subagent), not the target. Recovery: I re-read every claim against ps, git status and file mtimes before I used it (6 extra calls). What I wanted: the answer names which statements describe the fork, or the fork prompt says that a missing subagent or MCP server in the fork is not evidence about the target. Owner: session-bridge plugin (../claude-plugins/session-bridge), not the codescout binary.
