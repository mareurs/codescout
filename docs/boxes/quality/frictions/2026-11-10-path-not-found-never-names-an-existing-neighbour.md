---
kind: entry
status: fixed-verified
title: '`path_not_found` never names an existing neighbour'
closed: 2026-11-28
created: 2026-11-10
entry_kind: friction
fr: FR-7
friction_kind: discoverability
log:
- '2026-11-28 open -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: med
status_since: 2026-11-28
tool: read_file, symbols, edit_file
---

## FR-7 — `path_not_found` never names an existing neighbour

**Valid:** dated 2026-11-10

**Kind:** discoverability · **Tool:** `read_file`, `symbols`, `edit_file`, `doc`, `run_command` · **Severity:** med

**Status:** open

**Fix:** committed in `5bccb5bdf` (patch-id `435d16659a685a781431dbd04c8bdea81a4348d8`), 2026-11-11. The hint of `read_file`, `read_markdown` and the read-path resolver now names the nearest existing directory and the entries beside it. Checked live once on a rebuilt server: a read of `src/tools/run_command.rs` named `run_command/`. Not covered: `edit_file`, `doc` and `run_command` not-found errors, and the removed-worktree twin of a path. Status stays open until `usage.db` shows the effect.

`path_not_found` errors never name an existing neighbour. 309 rows: `read_file` 224, `symbols` 65, `edit_file` 7, `run_command` 7, `doc` 5, `references` 1. The causes are guessed doc slugs (82 `read_file` rows), a file that became a directory (`src/tools/run_command.rs` is now `src/tools/run_command/`), and paths under removed worktrees (17 `read_file` rows). The hint says "Check the path with tree" or "Use tree to explore". Of 7 `symbols` rows with a visible input, 0 show a corrected path next; all 7 went to `read_file`, `grep` or `run_command`. Agents recover, but by routing around, not by following the hint.

**Detail:** [path-not-found-errors-name-no-existing-neighbour.md](../../../trackers/frictions/path-not-found-errors-name-no-existing-neighbour.md)

**Index row:** | FR-7 | 2026-11-11 | med | discoverability | read_file, symbols, edit_file | open | **`path_not_found` never names an existing neighbour** — 309 rows; agents route around the hint |

## Closed

Fixed in ded710c7d (patch-id c6571573c3d2), 1604964f5 (patch-id 86bf1685e510) on experiments, reviewed by an Opus reviewer and green in the gate: Added the buffer-refusal test the reviewer asked for, added the zero-match note test, and made an out-of-enum mode value stop outranking a per-file output_mode. In resolve_output_mode, only mode "lines" or "files" now wins. So mode="count" with output_mode="files" is understood as mode="files", and 
