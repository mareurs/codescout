---
kind: entry
status: open
title: '`run_command` timeouts and failing commands are recorded as `success`'
created: 2026-11-10
entry_kind: friction
friction_kind: silent-failure
severity: high
status_since: 2026-11-10
tool: run_command
---

## FR-2 — `run_command` timeouts and failing commands are recorded as `success`

**Valid:** dated 2026-11-10

**Kind:** silent-failure (instrument) · **Tool:** `run_command`, `usage.db` · **Severity:** high

**Status:** open

**Fix (instrument, partial):** committed in `71af942f1` (patch-id `15e4b2dcea6d18427202725674902b5ad952c1d8`), 2026-11-11. `scripts/friction-probe.py` now reads `exit_code` and `timed_out` from the stored result (an MCP content list) and reports them beside the error counts. Measured: 2,132 of 36,014 readable `run_command` successes failed (2,033 non-zero exits, 99 timeouts; 5.9%), a floor. `outcome` is unchanged. The schema change that records the facts on every row is in `8b9e1c7f2` (see [[frictions:FR-3]]), so a server without `--debug` is counted too once it runs that build. `analyze-usage` and the pika do not read the columns yet.

`outcome` records whether the tool delivered a result, not whether the command passed. All 314 `run_command` rows whose output contains `timed_out` have `outcome='success'` (149 of them with `timed_out: true`). A text-pattern match also finds at least 1,734 success rows with a non-zero `exit_code`. Example: row 221568 ran `cargo test`, which exited 101, and the row says `success`. So `scripts/friction-probe.py` cannot see failed builds, failed tests or timeouts.

**Detail:** [run-command-timeouts-and-nonzero-exits-are-recorded-as-success.md](../../frictions/run-command-timeouts-and-nonzero-exits-are-recorded-as-success.md)

**Index row:** | FR-2 | 2026-11-11 | high | silent-failure | run_command | open | **`run_command` timeouts and failing commands are recorded as `success`** — the probe cannot see them |
