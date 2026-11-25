---
kind: entry
status: open
title: The `il3` gate refuses scratchpad writes with an unexpanded `$VAR` path
created: 2026-11-10
entry_kind: friction
fr: FR-15
friction_kind: gate-too-strict
severity: low
status_since: 2026-11-10
tool: run_command
---

## FR-15 — The `il3` gate refuses scratchpad writes with an unexpanded `$VAR` path

**Valid:** dated 2026-11-10

**Kind:** gate-too-strict · **Tool:** `run_command` · **Severity:** low

**Status:** open

**Fix (advice only):** committed in `0e1073e13` (patch-id `77e03a9222e115de427255e29b34ae3229c208f1`), 2026-11-11. The verdict is unchanged, by design: an unresolved path is blocked conservatively. A clause that only writes such a path now gets write advice (`create_file`, or the path written out) and not "use read_file". The regression question is settled by the code: the block is intended.

The `il3_shell_on_source` gate refuses scratchpad writes whose path starts with an unexpanded `$VAR`. 96 rows, 36 sessions, 2026-10-13 to 2026-11-09, which is after the closing of the bug of 2026-09-10 that covered the same mechanism. Example: row 291458, `cat > $S/opt.sh <<EOF`, refused with "this clause contains an unexpanded shell expansion … blocked conservatively". Of 5 sampled rows, 5 recovered on the next call; only 8 of 96 were followed by an `acknowledge_risk` rerun. Whether this is a regression of the fixed bug or a heredoc-only gap is not verified, because no code was read.

**Detail:** [il3-gate-refuses-scratchpad-writes-with-an-unexpanded-variable-path.md](../../../trackers/frictions/il3-gate-refuses-scratchpad-writes-with-an-unexpanded-variable-path.md)

**Index row:** | FR-15 | 2026-11-11 | low | gate-too-strict | run_command | open | **The `il3` gate refuses scratchpad writes with an unexpanded `$VAR` path** — 96 rows; possible regression of a fixed bug |
