---
kind: entry
status: open
title: '`symbols` answers "0 matches" as success when the language server failed'
created: 2026-11-10
entry_kind: friction
fr: FR-5
friction_kind: misleading-output
severity: med
status_since: 2026-11-10
tool: symbols
---

## FR-5 — `symbols` answers "0 matches" as success when the language server failed

**Valid:** dated 2026-11-10

**Kind:** misleading-output · **Tool:** `symbols` · **Severity:** med

**Status:** open

**Checked 2026-11-11, no change:** the zero already carries a warning that says "this 0 is not evidence the symbol is absent" (`src/tools/symbol/symbols.rs`, `display.rs`), so the negative result names its scope. Turning it into an error is a design choice, not a defect fix; it is not made.

71 successful `symbols` calls (2026-10-16 to 2026-11-09) return "0 matches" plus a warning that the language server gave no symbols. 46 say it answered `documentSymbol` with null, 19 say another mux instance holds the lock, 5 say it could not read the file for `didOpen`. The outcome is `success`. In the next 3 calls, 29 of 70 sessions use `run_command`, 25 use `grep` and 24 use `symbols` again. So agents catch the false zero, but they pay calls. The mux-lock cause is a known, mitigated bug.

**Detail:** [symbols-zero-matches-hides-a-failed-language-server.md](../../../trackers/frictions/symbols-zero-matches-hides-a-failed-language-server.md)

**Index row:** | FR-5 | 2026-11-11 | med | misleading-output | symbols | open | **`symbols` answers "0 matches" as success when the language server failed** — 71 rows, warning inside the text |
