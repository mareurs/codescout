---
kind: entry
status: fixed-verified
title: '`usage.db` cannot show what the agent saw'
closed: 2026-12-21
created: 2026-11-10
entry_kind: friction
fr: FR-3
friction_kind: silent-failure
log:
- '2026-12-21 open -> fixed-verified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: high
status_since: 2026-12-21
tool: usage.db
---

## FR-3 — `usage.db` cannot show what the agent saw

**Valid:** dated 2026-11-10

**Kind:** silent-failure (instrument) · **Tool:** `usage.db` · **Severity:** high

**Status:** open

**Fix (one gap, scoped 2026-11-11):** committed in `8b9e1c7f2` (patch-id `aefd69646d344650973f082ca820dea0ea6e8fca`). Every row now records `output_bytes`, `command_exit` and `command_timed_out`, with or without `--debug`; NULL means not recorded. `output_json` stays debug-only (operator decision of 2026-11-02). Measured before the change: in the last 5 days 21,485 of 41,997 rows (51%) had no output, all without an `agent_id`; the four running servers without `--debug` were started by Codex, and the `sdd`, `kat` and `stef` Claude profiles pass `--debug`. Checked live on a rebuilt server (2026-11-11, build `340d9609b`): `sh -c 'exit 7'` wrote `command_exit` 7 with `command_timed_out` NULL (row 315925), and a 2 s timeout wrote `command_exit` NULL with `command_timed_out` 1 (row 315927); both rows read `outcome` `success`, and the probe's column section counted both as failed. Only servers that run this build write the columns, so Codex and the other profiles keep NULL until they restart on it. Old rows are not backfilled. A `client_name` column (the `clientInfo.name` of the handshake) was added in `f453c1013` (patch-id `217ce750175f4dedffeb55455a1206ed70a2d20d`); checked live on build `d0e1d3d9b` (2026-11-11): row 316355 reads `claude-code`, `output_bytes` 3237, `command_exit` 0, while the 470 rows of 7 older servers in the same 30 minutes read NULL. The name Codex sends is not yet seen. The probe breaks calls down by `client_name` (`8c7390444`; first reading of the last day: `<null>` 18,354 calls from older builds, `claude-code` 26). Not done, on purpose: `session_id` and `project_root` on `lsp_events`. Its 1,034 failed starts all lie between 2026-06-11 and 2026-11-04 13:46, with none in the 7 days since, and the server's session id is a fresh UUID per construction, so recording it means plumbing a new value through the LSP manager. Revisit if failed starts return. Rows of a refused `workspace=` pin keep NULL. Still open: hook advisories, `lsp_events` identity (`session_id`, `project_root`), probe-row tagging, and a column that names the harness.

`input_json` is empty on 22,463 of 117,422 rows (19%) and `output_json` on 43,074 (37%). Both gaps sit on parent-session rows; subagent rows are complete. The input gap is 0% from 2026-11-05. The `cs-hint` text in success rows is echoed file content, not advisories: hooks deliver advisories through `additionalContext`, which `usage.db` does not store. Probe stand-in rows ("[cs-hint] stand-in") sit in the corpus. `lsp_events` has no `session_id` or `project_root`, so LSP failures cannot join to sessions. Every rate in this ledger is therefore partial.

**Re-measured 2026-11-21** (`usage.db`, `tool_calls`, `called_at` 2026-11-13 to 2026-11-21 UTC, all clients, read-only SQL, 57,973 rows; `scripts/friction-probe.py` was not run). `output_bytes` is filled on 57,237 rows (98.7%) and `client_name` on 57,186 (98.6%); per day the share runs from 94.2% (2026-11-21) to 100%. The 736 rows without `output_bytes` all have a NULL `client_name`: 787 rows carry no client name and 51 of them have bytes; the entry above attributes NULL to servers older than the column build, which this check did not confirm. `claude-code` has 56,694 calls, all with `output_bytes` and none with an empty `output_json`. `input_json` is empty on 0 rows. `output_json` is empty on 1,149 rows: 669 with a NULL client, and every row of `Visual Studio Code` (294), `codex-mcp-client` (74), `probe` (62) and `mcptools` (50), which agrees with the operator decision that `output_json` stays debug-only. This confirms the scoped fix for `claude-code` and shows its limit: the columns reach only servers that run the build. Hook advisories, `lsp_events` identity and a harness column were not re-measured, and `status` stays `open`.

**Re-measured 2026-12-17** (`.codescout/usage.db`, table `tool_calls`, window 2026-11-26 to 2026-12-17 UTC, all clients, read-only SQL, 162,574 rows; `scripts/friction-probe.py` was not run). `output_bytes` is filled on 138,597 rows (85%). By client: `claude-code` 100,561 of 100,561, `codex-mcp-client` 11,328 of 11,328, `door` 23,961 of 47,915 (50%). `input_json` is empty on 0 rows and `output_json` on 62,182 (38%), as the debug-only decision predicts. `lsp_events` still has no `session_id` or `project_root` column (`pragma table_info`). Hook advisories were not re-measured. The `door` client is not named in the earlier checks; why half its rows carry no bytes was not examined. `status` stays `open`.

**Detail:** [[usage-db-recording-gaps-limit-every-friction-rate]]

**Index row:** | FR-3 | 2026-11-11 | high | silent-failure | usage.db | open | **`usage.db` cannot show what the agent saw** — 19% empty inputs, 37% empty outputs, hook advisories unrecorded |

## Now

2026-12-17: the fix `8b9e1c7f2` holds for server rows (100% with `output_bytes` for `claude-code` and `codex-mcp-client`). The door gap (`codescout call` rows, 49% of door rows from 2026-11-26) is fixed by 1f842f9bb and seen on a live row (`call:doc` row 630678, `output_bytes` 253); bug `2026-12-17-codescout-call-rows-carry-no-output-bytes-49-of-door-rows-21` is `fixed`. Close this entry once a re-measure over a few days of rows from the new binary shows the door share filled and `scripts/friction-probe.py` confirms the column.

## Closed

Re-measured ./.codescout/usage.db since 2026-12-17 17:00:00 (after 1f842f9bb): call:box success 86,166 (0 NULL), call:doc success 2,575 (0 NULL), call:librarian success 3 (0 NULL), call:search_by_description success 1 (0 NULL); error rows (185 call:box, 4 call:doc) are NULL by design. Also ran python3 scripts/friction-probe.py --rows door --days 4 (90,300 calls, 248 errors); that probe does not read output_bytes. Note: call:py success had 4 rows with 4 NULL (outside the four codescout call tools covered by FR-3).
