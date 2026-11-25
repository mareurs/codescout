---
kind: entry
status: open
title: '`edit_code` was retried ten times on a null `documentSymbol`'
created: 2026-11-10
entry_kind: friction
fr: FR-12
friction_kind: hint-ineffective
severity: med
status_since: 2026-11-10
tool: edit_code
---

## FR-12 — `edit_code` was retried ten times on a null `documentSymbol`

**Valid:** dated 2026-11-10

**Kind:** hint-ineffective · **Tool:** `edit_code` · **Severity:** med

**Status:** open

**Fix:** committed in `ae0672af7` (patch-id `8f28b3431acea84317d3d2dd6cac6c78ec9d10e2`), 2026-11-11. A repeated null for one file changes the advice from the third call. Not run against a live rust-analyzer. The hint text is shared by `references`, `symbols` and `edit_code`.

22 `lsp_document_symbol_null` rows (21 insert, 1 replace; 8 sessions; 2026-10-24 to 2026-11-01). One session retried the same `insert` ten times between 12:41 and 13:12 UTC on 2026-10-31 (ids 240585 to 240698), on `src/tools/run_command/attribution.rs`. Between the retries it ran `run_command` sleeps of 60, 90 and 120 seconds and `pgrep`. `edit_file` was used four times to route around and each worked. The error says "Retry shortly" and never changes after repeats. The causes are known and fixed or mitigated (a null window that outlasts the 5 s budget, and a rust-analyzer watcher that walks symlinked directories). The remaining friction is the advice.

**Detail:** [edit-code-retried-the-same-insert-ten-times-on-a-null-document-symbol.md](../../../trackers/frictions/edit-code-retried-the-same-insert-ten-times-on-a-null-document-symbol.md)

**Index row:** | FR-12 | 2026-11-11 | med | hint-ineffective | edit_code | open | **`edit_code` was retried ten times on a null `documentSymbol` while the hint said "Retry shortly"** — 22 rows, 8 sessions |
