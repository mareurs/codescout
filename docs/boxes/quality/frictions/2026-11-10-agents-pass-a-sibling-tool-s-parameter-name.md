---
kind: entry
status: fixed-verified
title: Agents pass a sibling tool's parameter name
closed: 2026-11-28
created: 2026-11-10
entry_kind: friction
fr: FR-11
friction_kind: param-confusion
log:
- '2026-11-28 open -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
tool: edit_code, edit_file, grep, doc
---

## FR-11 — Agents pass a sibling tool's parameter name

**Valid:** dated 2026-11-10

**Kind:** param-confusion · **Tool:** `edit_code`, `edit_file`, `grep`, `doc` · **Severity:** low

**Status:** open

**Fix (edit_code part):** committed in `54e9194fa` (patch-id `445e47d5da2926863d220e23341990b56d4637cd`), 2026-11-11. `edit_code` accepts `code`, `new_body`, `new_code` and `new_source` for `body`. Also in `c2b8a572d`: `grep` honours `head_limit` as the result cap when `limit` is absent. Checked live on a rebuilt server (2026-11-12, binary built 13:49 EET): `edit_code(new_body=…)` on a symbol that does not exist returned `corrections.param_aliases` (`'new_body' is not a parameter of edit_code — corrected to 'body'`) and the symbol-not-found error, with no write; `grep(head_limit=3)` with no `limit` returned 3 matches and the message `limit=3`. One call each; the other three `body` aliases and the `edit_file`/`doc` rows were not run. Status stays open until `usage.db` shows the effect.

Agents pass the parameter name of a sibling tool, 143 rows in all. `edit_code`: 34 `missing_required_param` rows (29 sessions) with `code`, `new_body`, `new_code` or `new_source` for `body`, and `name` or `name_path` for `symbol`. `edit_file`: 56 rows (26 sessions) with `body` for `new_string` and `old` for `old_string`. `grep`: 38 `param_not_applied` rows with `output_mode` (23 `count`, 9 `files_with_matches`, 6 `files`) for `mode`. `doc(update)`: 15 rows with custom patch keys (`closed`, `unverified`, `heading`, `patch_note`). Recovery is quick: 71% of the `edit_file` rows and 20 of 34 `edit_code` rows were followed by a success. The errors are actionable. The recurrence shows that the name is the agent's default.

**Detail:** [agents-pass-a-sibling-tools-parameter-name.md](../../../trackers/frictions/agents-pass-a-sibling-tools-parameter-name.md)

**Index row:** | FR-11 | 2026-11-11 | low | param-confusion | edit_code, edit_file, grep, doc | open | **Agents pass a sibling tool's parameter name** — 143 rows across four tools; recovery is quick |

## Closed

Fixed in ded710c7d (patch-id c6571573c3d2), 1604964f5 (patch-id 86bf1685e510) on experiments, reviewed by an Opus reviewer and green in the gate: Added the buffer-refusal test the reviewer asked for, added the zero-match note test, and made an out-of-enum mode value stop outranking a per-file output_mode. In resolve_output_mode, only mode "lines" or "files" now wins. So mode="count" with output_mode="files" is understood as mode="files", and 
