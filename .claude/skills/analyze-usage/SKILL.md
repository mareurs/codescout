---
name: analyze-usage
description: Use when asked to analyze codescout tool usage, check for error patterns, audit tool health, generate a usage report, spot anti-patterns, or clear usage statistics to start fresh.
---

# analyze-usage

Read every codescout `usage.db` under `~/work`, run the fixed queries below, and report what the numbers say. Findings that need a fix become frictions. Point-in-time snapshot only: for one ad-hoc question, run `sqlite3` directly.

- `/analyze-usage` — analysis of all projects
- `/analyze-usage <project>` — one project
- `/analyze-usage clear [<project>]` — clear usage data (see Clear Mode)

## What the data is

Read this before you quote a number.

- **Scope.** A row is one codescout MCP call, or a door or native row (below). Native Grep, Bash, Agent and WebFetch are not recorded, so a zero means "not recorded", never "none happened".
- **Door and native rows.** `tool_name LIKE 'call:%'` is `codescout call`, `box`, `doc` or `py` (`client_name` is `--client` / `CODESCOUT_CLIENT`, else `door:<caller>` or `door:<harness>`, else `door`); `tool_name LIKE 'native:%'` is a native Read, Edit or Write that the `codescout box at` hook saw (`client_name` `native`). Neither is an MCP call: leave them out of MCP totals and report them apart. MCP rows carry the client (`claude-code`, `codex-mcp-client`, …); `NULL` is a row from an older build.
- **`outcome`.** `success` means the tool answered, not that the command passed. `error` and `recoverable_error` are both failures of the call; count both, and report them apart (`recoverable_error` is the larger one).
- **A failed command** has `command_exit != 0` or `command_timed_out = 1`. `NULL` means "not recorded", never "passed". `command_held = 1` means the danger gate held the command and ran nothing. A background start has no exit until its job ends while the server still runs.
- **A warned answer** reads `success`. `completeness_cause` says why the tool warned: `no_server` (no language server for the language, permanent), `server_failed` (a server exists but gave nothing; a retry may help), `walk_incomplete` (the project walk missed part of the tree) or `search_cut` (the budget cut the search). References adds `index_cold` (the server gave no location at all), `lsp_sparse` (no use outside the definition file, yet the text scan finds the name elsewhere), `scan_incomplete` (that zero, with a text scan that did not cover the project) and `call_sites_exceed_refs` (more call sites than references). Call_graph adds `hops_unanalyzed` (it could not analyze a hop) and also writes `scan_incomplete` when its fallback source walk fell short; with both, `hops_unanalyzed` wins. Grep adds `glob_starved` (the glob admitted no file), `binary_only` (every admitted file was binary), `hidden_skipped` (hidden paths were not searched) and `gitignored` (`include_hidden` lifted the dotfile filter, gitignore still stands), and writes `walk_incomplete` for unreadable entries; with several clauses it records the first in that order. Tree writes `hidden_skipped` when it withheld hidden entries. Edit_code writes `rename_declaration_only` (a rename reached only the declaration file while other source files name the old identifier) and `removed_still_named` (a removal left source files naming the symbol). `NULL` means no warning, a tool that names no cause yet, or a row from before the column. Only `symbols`, `references`, `call_graph`, `grep`, `tree` and `edit_code` write it today.
- **Sizes.** `output_bytes` is the text the caller received. `overflowed` marks a result moved to a buffer. `input_json` and `output_json` are kept only when the server ran with `--debug`; count rows without `input_json` before you read a list that depends on it.
- **Retention.** Rows older than 30 days are swept, so every window is at most 30 days.
- Columns recorded but not queried here: `id`, `codescout_sha`, `project_sha`, `cc_session_id`, `friction_target`, `overflow_tokens`, `project_root`, `codescout_dirty`, `agent_id`, `started_at`, `emitted_output_id`, `read_output_ids`, `effect_class`, `tool_use_id`, `deliveries_json`, `observed_changed`, `attribution_outcome`, `attribution_ms`, `first_response_ms`. `concept_searches` holds at most one row per tool call, joined by `tool_call_id` to `tool_calls.id`; its columns `called_at`, `source`, `detector_version`, `pattern`, `query`, `scope`, `score`, `fired`, `signals_json`, `reason`, `grep_hit_lines`, `grep_hit_files`, `grep_files_json`, `outcome` (`not_concept`, `off`, `withheld`, `busy`, `attached`, `no_hits`, `timeout`, `search_error`; only `attached` means a block was sent), `error`, `hits_json`, `attached_bytes` and `search_ms` are recorded but not queried here.

## Analysis

### 1. Discover DBs

```bash
find ~/work -path "*/.codescout/usage.db"
```

Filter to the project the user named. Nested DBs (`codescout/crates/x/.codescout/usage.db`) are projects of their own. With none found, stop: "No usage.db files found under ~/work. Activate a codescout project once first."

### 2. Query each DB

Run each with `sqlite3 -column <db> "…"`. Skip a project whose A returns `total_calls < 20`; list it in one summary row at the end.

**A. Overview**
```sql
SELECT COALESCE(SUM(tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%'),0) AS total_calls,
       SUM(tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%' AND outcome='error') AS errors,
       SUM(tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%' AND outcome='recoverable_error') AS recoverable,
       MIN(CASE WHEN tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%' THEN DATE(called_at) END) AS from_date,
       MAX(CASE WHEN tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%' THEN DATE(called_at) END) AS to_date,
       COUNT(DISTINCT CASE WHEN tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%' THEN session_id END) AS sessions,
       COALESCE(SUM(tool_name LIKE 'call:%'),0) AS door_calls,
       COALESCE(SUM(tool_name LIKE 'native:%'),0) AS native_calls
FROM tool_calls;
```

**B. Tools** (MCP only)
```sql
SELECT tool_name, COUNT(*) AS calls,
       SUM(outcome='error') AS errors, SUM(outcome='recoverable_error') AS recoverable,
       SUM(overflowed) AS overflows, ROUND(AVG(output_bytes)) AS avg_bytes,
       ROUND(AVG(latency_ms)) AS avg_ms, MAX(latency_ms) AS max_ms,
       SUM(latency_ms >= 10000) AS gt10s
FROM tool_calls WHERE tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%'
GROUP BY tool_name ORDER BY calls DESC;
```

**C. Errors** (top 15, grouped by cause when `err_family` is set)
```sql
SELECT tool_name, COALESCE(err_family, error_msg) AS cause, outcome, COUNT(*) AS n
FROM tool_calls WHERE outcome IN ('error','recoverable_error') AND tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%'
GROUP BY tool_name, cause, outcome ORDER BY n DESC LIMIT 15;
```

**D. Commands**
```sql
SELECT COUNT(*) AS runs,
       SUM(command_exit != 0 OR command_timed_out = 1) AS failed,
       COALESCE(SUM(command_held = 1),0) AS held,
       SUM(command_exit IS NULL AND command_held IS NULL) AS no_exit,
       SUM(latency_ms > 10000) AS over_10s
FROM tool_calls WHERE tool_name='run_command';
```
For the failed ones by cause and for repeated errors, run `python3 scripts/friction-probe.py --db <db>` and read its "run_command failures recorded as success" section.

**E. Clients**
```sql
SELECT COALESCE(client_name,'(none)') AS client, COUNT(*) AS calls,
       SUM(outcome IN ('error','recoverable_error')) AS errors
FROM tool_calls GROUP BY client_name ORDER BY calls DESC;
```

**F. Sessions** (top 10; the drill-down in step 4 reads this)
```sql
SELECT session_id, COUNT(*) AS calls,
       SUM(outcome IN ('error','recoverable_error')) AS errors,
       GROUP_CONCAT(DISTINCT tool_name) AS tools
FROM tool_calls WHERE session_id IS NOT NULL AND tool_name NOT LIKE 'call:%' AND tool_name NOT LIKE 'native:%'
GROUP BY session_id ORDER BY calls DESC LIMIT 10;
```

**G. LSP** (empty is healthy for `failed`)
```sql
SELECT language, reason, outcome, COUNT(*) AS n,
       ROUND(AVG(handshake_ms)) AS avg_handshake_ms, MAX(error) AS error
FROM lsp_events GROUP BY language, reason, outcome ORDER BY n DESC;
```

### 3. Report

Print inline, cross-project summary first. Omit a section with no rows.

```
## Usage Analysis — YYYY-MM-DD
Projects scanned: N | Calls: X | Errors: E | Recoverable: R | Failed commands: C | Sessions: S

### Top Issues
1. [project] <issue, with its number>
```

Four to six issues, ordered: failed commands and errors, then overflows, latency, LSP. Compare errors and failed commands with the call total, never with `outcome='error'` alone.

For each issue that needs a fix, run `codescout box find "<words>"` first, and file it with `codescout box frictions note --title "…" --tool <name>` only when nothing known matches. Write a report file (`docs/usage-reports/YYYY-MM-DD-usage-analysis.md`) only when the user asks for one.

### 4. Drill down (when warranted)

Drill into a session from F when it has more than 50 calls, an error rate above 10%, or many overflows. Use the `claude-traces` skill for the session's full tool sequence, cost and stop reasons: usage.db alone does not show the native tool sequence. A `max_tokens` stop is a context overflow; flag it.

## Clear Mode

Resets usage data. Never clear without an explicit "yes".

### 1. Discover DBs

As in analysis mode, filtered to the project named after `clear`.

### 2. Show what will be cleared

List each DB with `sqlite3 <db> "SELECT COUNT(*) FROM tool_calls;"`, then ask: "About to clear usage data from N project(s) … This cannot be undone. Confirm?" Anything but "yes" or "y" cancels.

### 3. Clear each DB

```bash
sqlite3 <db> "DELETE FROM tool_calls; DELETE FROM lsp_events; DELETE FROM concept_searches; VACUUM;"
```

Never delete the `.db` file: `DELETE` and `VACUUM` keep the schema.

### 4. Report

One line per project with the calls removed, then the total.

## Common Mistakes

- Using `find .`: the working directory does not hold every project. Use `~/work`.
- Counting `outcome='error'` alone, or counting `call:` rows as MCP calls.
- Reading `success` on `run_command` as "the command passed".
- Trusting a native-tool count from usage.db: it holds only the native Read, Edit and Write that the `codescout box at` hook saw.
