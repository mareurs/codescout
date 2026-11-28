---
kind: entry
status: wontfix
title: The `il1` source-read gate is followed by a plain repeat in a fifth of cases
closed: 2026-11-28
created: 2026-11-10
entry_kind: friction
fr: FR-9
friction_kind: hint-ineffective
log:
- '2026-11-28 open -> wontfix codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
tool: read_file
---

## FR-9 — The `il1` source-read gate is followed by a plain repeat in a fifth of cases

**Valid:** dated 2026-11-10

**Kind:** hint-ineffective · **Tool:** `read_file` · **Severity:** low

**Status:** open

**Checked 2026-11-11, no change:** the idea of this entry already exists. The refusal in `src/tools/read_file.rs` names up to three overlapping symbols and builds a ready `symbols(name=..., include_body=true)` call, and it orders the two escapes by measured thresholds. A comment there records that a stronger always-loaded text was measured and refuted. The 75 repeats are an agent habit, not missing text.

The source-read gate `il1_read_overlaps_symbol` fired 354 times (35% of all `read_file` errors). Of 327 rows with a visible input, 181 (55%) got the content in one call: `symbols` 96, `read_file` with `force=true` 85. The residue is 75 plain `read_file` repeats that failed again, 43 of them on the same file. The gate itself is healthy; the repeat shows that the hint text is not always read.

**Detail:** [il1-gate-is-followed-by-a-plain-repeat-in-a-fifth-of-cases.md](../../../trackers/frictions/il1-gate-is-followed-by-a-plain-repeat-in-a-fifth-of-cases.md)

**Index row:** | FR-9 | 2026-11-11 | low | hint-ineffective | read_file | open | **The `il1` source-read gate is followed by a plain repeat in a fifth of cases** — 75 of 327 |

## Closed

The il1_read_overlaps_symbol refusal was removed in f4d04ddac. A range read of source is served, and force changes nothing (read_file.rs tests a_range_overlapping_a_symbol_is_served and force_does_not_change_a_source_range). The only remaining mentions are the usage/db.rs history classifier arms.
