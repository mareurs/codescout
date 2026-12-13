---
kind: entry
status: open
title: A field the client fills is marked for the model to leave out
codescout: unverified
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: claude-artifacts/publish_files, upload_asset; Claude Code/PublishPlugin
status_since: 2026-12-13
surface: tool-schema
---

**Valid:** dated 2026-12-13

**Quote:** `publish_files` `uri`: "Leave out: the client fills it in." `PublishPlugin` `question`: "Leave out. The tool fills it with the same question as data".

**Pattern:** trusted fields come from the client, so the model cannot forge them; the schema still shows them, so the model knows they exist.

**codescout:** unverified.
