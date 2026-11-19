---
kind: entry
status: done
title: CLI doc verbs create, update, move and link skip the audit verb stamp
closed: 2026-11-19
created: 2026-11-18
direction: code-mode
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-19 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/issues/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md
status_since: 2026-11-19
---

**What is open:** bug, status open. The MCP `doc` tool stamps `doc.<action>` on the catalog connection before it dispatches. The CLI verbs `codescout doc create`, `update`, `move` and `link` call the action functions directly and set no stamp; only `codescout doc augment` sets one (per the bug file). The door `codescout call doc` is a different path and does stamp.

**What would close it:** stamp in the four verbs, or send them through the door; then a test that reads the audit shard.

**Re-checked on 2026-11-19:** reproduced for `create` and `update` (verb NULL in `catalog_audit`; the door gives `doc.update`); `move` and `link` were not run. Details are in the bug file.

**Closed 2026-11-19 by `1cd40e1ce`, `8555991d3` and `e3f007079`, merged into `experiments` as `c4743208b`.** Variant 1 (a local stamp, as in `doc_augment.rs:128`), through a `*_call` seam per verb; `doc event create` had the same gap and is stamped too. Five unit tests and one end-to-end test through the real binary (`tests/cli_doc_audit_verb.rs`); before the stamp the five unit tests failed with `left: None`. 14 mutations, all killed. Gate green on the merged tree; Windows clippy `-D warnings` and the `cli::doc` lib tests green. `move` and `link` are now covered by the end-to-end test, which the 2026-11-19 re-check had not run. Not fixed: `audit-doc-refs` and `doctor --fix` have the same gap ([[2026-11-19-cli-audit-doc-refs-and-doctor-fix-write-audited-tables-without-an-audit-verb]]), and the CLI verbs still skip `name_the_target` and probably `resolve_doc_refs`. The bug file is closed: `docs/issues/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md`.
