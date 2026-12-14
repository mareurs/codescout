---
kind: entry
status: current
title: A model reads a note after a tool response, from the post-phase engines
anchors:
- src/engines/emitters.rs#emit_session_opener sha256:eae97e80ee6921b68bced8ea67d42c6d70c9a76a28d4508740876c9b7a83ad80
- src/engines/emitters.rs#emit_guide_sections sha256:15f7ff1850f8a26bb9af5228c25a0acf680dff5cd66269ef6fde599a2b2c5b01
- src/engines/emitters.rs#emit_operator_rules sha256:ad1435547a4d50d04c35fdcb6864635dd327a20af0c73c250a4bedffd006c90a
- src/engines/emitters.rs#emit_anchored_entries sha256:db3ee12379b95ed033ce915673aa4eaa92e5834759e6ee92980c78195ed0f2af
- src/engines/emitters.rs#emit_stale_anchors sha256:f0d5fd7590f28858854266ca6cd7d1625fdaa4982f462acd7adefb19bfb7f2d3
- src/engines/emitters.rs#emit_anchor_teach sha256:70635d55b1aff0fa1ef9844ad9018e74884b5960b01d140147d9d0e45719da5b
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: a model after a tool call
ships: all
status_since: 2026-12-13
---

**When:** after a tool call, `src/engines/emitters.rs` holds six engines that each may add a trailing block to the response: `emit_session_opener` and `emit_guide_sections` carry guides ([[2026-12-13-every-session-reads-an-opening-guide-in-the-trailing-block]], [[2026-12-13-a-model-reads-a-guide-and-its-hint-after-the-first-tool-call]]); `emit_operator_rules` a rule for this call shape; `emit_anchored_entries` what rests on the file the call names; `emit_stale_anchors` the drift of a spec or plan the call names; `emit_anchor_teach` a line for a spec or plan the call wrote with no anchors. These are the blocks `<!-- operator-rule … -->`, `<!-- box entries anchored at … -->`, `<!-- documents that rest on … -->` and `<!-- this document has no anchors … -->`.
**Fed by:** the guide ledger of the session (a block is stamped, so it comes once) and the call context `PostCtx`: the call selector, the result value, the entries anchored at the file the call names, the document drift and the document without anchors. Each engine declines when its input is empty.
**Holds / Must not hold:** `emit_guide_sections` alone sets `_guide_hint`; the others never do, because that single field belongs to the guide corpus (`emit_operator_rules` doc). The anchored-entries block shows at most `ANCHORED_SHOWN` (3) box entries, and the documents block at most `DOCS_BLOCK_MAX` (400 B); a stale-anchors block at most `STALE_BLOCK_MAX` (400 B). Document text is escaped so `-->` cannot close the comment early (`inline_text`). The door runs the guide and the anchor-teach engines too: [[2026-12-13-a-caller-of-codescout-call-reads-a-guide-and-a-teach-line-in]].
