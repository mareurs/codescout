---
kind: entry
status: open
title: A negative result says what it did not see
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/RemoteTrigger; claude-artifacts/list_artifacts; SendMessage
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `RemoteTrigger`: "so an empty or short list does not prove the scheduled task never fired". `list_artifacts`: "search_incomplete says when that part of the search was cut short." `SendMessage`: "never treat silence as agreement."

**Pattern:** an empty answer names the scope it examined, so the agent does not read absence as proof.

**codescout:** has: [[2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays]].
