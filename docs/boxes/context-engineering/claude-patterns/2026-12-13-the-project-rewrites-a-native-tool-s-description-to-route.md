---
kind: entry
status: open
title: The project rewrites a native tool's description to route the agent before its first call
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: policy
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/Bash, Read
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `Bash`: "IN THIS PROJECT call the codescout tool run_command(command=...) instead of this one. … This native tool is only a fallback."

**Hook output:** after a native `Bash` call, a hook ran it as `run_command` and said "[codescout-redirect] native Bash ran as codescout run_command". It is a response, not a tool text, so the quote check does not read it.

**Pattern:** routing at the point of choice. The redirect sits in the text the agent reads when it picks a tool, and a hook catches the call that slips through.

**codescout:** has. Both texts reached this session (2026-12-13); the hook is part of `codescout-companion`.
