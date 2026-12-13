---
kind: entry
status: dropped
title: A field the client fills is marked for the model to leave out
closed: 2026-12-13
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:marked_by codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> dropped codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: operator
retrieved: 2026-12-13
source: claude-artifacts/publish_files, upload_asset; Claude Code/PublishPlugin
status_since: 2026-12-13
surface: tool-schema
---

**Valid:** dated 2026-12-13

**Quote:** `publish_files` `uri`: "Leave out: the client fills it in." `PublishPlugin` `question`: "Leave out. The tool fills it with the same question as data".

**Pattern:** trusted fields come from the client, so the model cannot forge them; the schema still shows them, so the model knows they exist.

**codescout:** partial. The goal is met by another channel: codescout reads the caller's identity from the request's `_meta` (`claudecode/toolUseId`, `sessionId`, `threadId`; tests in `src/server.rs:14467-14661` and `src/server/native_context_tests.rs`), which the model does not write. No codescout schema has a field marked "leave out".

## Closed

The operator marked it on 2026-12-13: no gap worth work. codescout meets the goal by another channel: it reads the caller's identity from the request's `_meta` (`claudecode/toolUseId`, `sessionId`, `threadId`), which the model does not write, so no schema field needs a "leave out" mark.
