---
kind: entry
status: open
title: CLI doc verbs create, update, move and link skip the audit verb stamp
created: 2026-11-18
direction: code-mode
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/issues/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md
status_since: 2026-11-18
---

**What is open:** bug, status open. The MCP `doc` tool stamps `doc.<action>` on the catalog connection before it dispatches. The CLI verbs `codescout doc create`, `update`, `move` and `link` call the action functions directly and set no stamp; only `codescout doc augment` sets one (per the bug file). The door `codescout call doc` is a different path and does stamp.

**What would close it:** stamp in the four verbs, or send them through the door; then a test that reads the audit shard.

**Re-checked on 2026-11-19:** reproduced for `create` and `update` (verb NULL in `catalog_audit`; the door gives `doc.update`); `move` and `link` were not run. Details are in the bug file.
