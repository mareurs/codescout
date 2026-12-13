---
kind: entry
status: promoted
title: Bytes on disk go to the server by path, and never pass through the model
closed: 2026-12-13
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:marked_by codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:promoted_to codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: operator
promoted_to: knowledge/horizon/2026-12-13-a-write-takes-its-content-from-a-file-or-a-buffer-so-bytes
retrieved: 2026-12-13
source: claude-artifacts/publish_files, upload_asset
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `publish_files`: "Publish an artifact from files on disk: their bytes do not pass through you." The pages guide: "put any dataset over about 100 KB beside the page … since whoever changes the page next usually reads all its HTML." With a safety rule: "Claude reads the whole file before publishing it, even when the person asks it not to."

**Pattern:** a path in place of content. The model spends no tokens on bytes it did not write, and the next reader does not read them either. The safety rule keeps the model responsible for what it sends.

**Promoted to:** [[2026-12-13-a-write-takes-its-content-from-a-file-or-a-buffer-so-bytes]]

**codescout:** partial. Large output stays out of the context as `@cmd_*` and `@file_*` buffers. But `create_file` takes its `content` inline, so a file the agent writes still passes through the model.

## Closed

The operator marked it on 2026-12-13 and it became the idea [[2026-12-13-a-write-takes-its-content-from-a-file-or-a-buffer-so-bytes]] in knowledge/horizon.
