---
kind: entry
status: open
title: When the server drops unknown keys, the agent is told to check the echo
codescout: unverified
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/RemoteTrigger
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** "The server drops keys it does not know, inside filter too, so check that the response shows the filter. If what the user wants cannot be expressed, tell them rather than sending a wider request."

**Pattern:** verify by echo. A silent drop widens the request; reading it back catches that.

**codescout:** unverified. Whether codescout tools refuse or drop an unknown argument was not checked.
