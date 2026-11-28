---
kind: entry
status: done-archived
title: 'BL-61: ZOMBIE WATCH: `references` answers a warming LSP with `symbol not found`'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-61
**Task:** ZOMBIE WATCH: `references` answers a warming LSP with `symbol not found`
**Status:** done-archived
**Status note:** **done-archived** 2026-09-24 — bug is `fixed` + archived. The trigger fired twice on 09-24; the cause was measured as rust-analyzer's successful `null` during a crate-graph swap, read as no symbols. Fixed in `e26da0b2`, patch-id `65ab673b…`.
**Bug:** [[2026-08-27-references-symbol-not-found-while-lsp-warms]]
**Phase:** 3

### BL-61 — ZOMBIE WATCH: `references` answers a warming LSP with `symbol not found`

**Status:** done-archived — 2026-09-24. **Valid:** dated 2026-09-24

`docs/issues/archive/2026-08-27-references-symbol-not-found-while-lsp-warms.md` (`7bdeb054a5ab2f46`), `status: fixed`. The re-open trigger fired twice on 2026-09-24, under four parallel subagents against a 1–2 s old rust-analyzer. A boundary probe then found the mechanism: rust-analyzer answers `documentSymbol` with a successful `null` while it swaps its crate graph, and `LspClient::document_symbols` read that as "no symbols". Fixed in `e26da0b2` (patch-id `65ab673b88f82817b3c85466671a28a969c7ddd1`). A `null` is now re-asked within a budget, and a persistent one is reported as "no answer". The watch's standing claim, "its cold-start mechanism is already refuted", was true only of the 19 s probe age. The window is sub-second and earlier than that.
