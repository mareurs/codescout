---
kind: entry
status: open
title: The server instructions carry decision rules keyed on how the request is worded
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: policy
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/server instructions
status_since: 2026-12-13
surface: server-instructions
---

**Valid:** dated 2026-12-13

**Quote:** "When the person asks only for Claude's own verdict, such as \"should we ship this?\", and names no one else who will read it, Claude gives the answer in its reply and offers the page in one line instead of publishing it."

**Pattern:** the policy for when to call lives in the server's instructions, with cues the model can match in the user's words.

**codescout:** has. codescout's server instructions carry its Iron Laws and a search/edit decision quickref (seen in this session's MCP instructions).
