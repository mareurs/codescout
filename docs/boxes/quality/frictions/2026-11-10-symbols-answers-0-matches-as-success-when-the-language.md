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

**Detail:** [[symbols-zero-matches-hides-a-failed-language-server]]

**Index row:** | FR-5 | 2026-11-11 | med | misleading-output | symbols | open | **`symbols` answers "0 matches" as success when the language server failed** — 71 rows, warning inside the text |


**Mined 2026-12-03 (`usage.db`, rows from 2026-11-07, `outcome=success`, `output_json` present):** `output_json` is stored for only part of the rows (`symbols` 13,708 of 20,272; `references` 523 of 1,021; `call_graph` 21 of 107), so every count below covers that subset. Read with `json_extract` on `$[0].text`, never `LIKE` on the whole column: `grep` rows quote the warning text from source.

Of 13,708 `symbols` rows, 325 answer `0 matches`: 96 carry the warning, 229 are bare.

| Week | rows | bare 0 | warned 0 | causes of the warned 0 |
|---|---|---|---|---|
| 11-02 | 299 | 11 | 3 | missing-path 2, server-null 1 |
| 11-09 | 3,142 | 42 | 11 | missing-path 4, server-null 7 |
| 11-16 | 4,815 | 71 | 46 | missing-path 19, server-null 26, no-server 1 |
| 11-23 | 4,170 | 83 | 16 | missing-path 11, no-server 4, timeout 1 |
| 11-30 (3 days) | 1,282 | 22 | 20 | no-server 20 |

- **missing-path (36):** `Failed to read file for didOpen … No such file`. The path no longer exists (`src/agent.rs`, `src/tools/file_summary.rs` became directory modules). Not a server failure; the warning says "Retry shortly", which is wrong.
- **no-server-for-language (25, rising):** `No LSP server configured for language: markdown`. 20 of the 42 zeros in the week of 11-30. Permanent, and "Retry shortly" is wrong here too.
- **server-null (34):** last seen in the week of 11-16. This coincides with the 2026-11-18 worktree-routing fix (memory `lsp-worktree-routing-state-20261118`); the cause is not verified in code.
- **mux-lock:** 0 in this population (FR-5 named it).
- After a warned 0, the next call within 180 s is `grep` 45, `symbols` 29, `read_file` 10, `run_command` 5, none 6.

**Bare zeros (229) are a separate cost.** 75 are followed within 180 s, in the same session, by a call that names the same symbol and returns matches (an upper bound; only some were read). Verified case: `symbols(name="entry_tokens_by_line", path="src/librarian/catalog/chunk.rs")` returns `0 matches`; row 324532 finds it 11 s later in `src/librarian/entry_token.rs`. The zero is true for the path, and the answer does not say where the symbol is. This is a wrong-path cost, not a false zero.

**Same family in other tools** (same subset): `references` 66 of 523 carry "LSP returned N references outside the definition file, but `X` appears as a whole word…"; `call_graph` 4 of 21 carry "could not analyze N hop(s) … timed out".

**Recording gap:** every one of these rows has `outcome=success`, `err_family` NULL and `error_msg` NULL. The delivered text of `symbols`, `references`, `call_graph`, `grep`, `tree` and `symbol_at` is `OutputForm::Text`, so `result_facts` (`src/usage/mod.rs`) cannot read `completeness_warning`. `record_content` already scopes three task-local sinks per call (`DELIVERY_SINK`, `OBSERVED_SINK`, `ATTRIBUTION_SINK`); a fourth for the cause fits that shape ([[2026-12-03-completeness-cause-the-usage-recorder-already-has-a-per-call]]).

**Landed 2026-12-04 (not pushed; `./scripts/gate.sh` green, exit 0 on all lanes):**
- `18fbdb293`: a name search on a path that does not exist is refused with a hint that names the neighbour (missing-path, 36 of 96 warned zeros).
- `2f415f1a5`: a language with no server (`NoServerConfigured`) is no longer told to retry; its advice is `grep` or `read_file`. A single-file overview of a language with no server and no grammar gets the same advice (no-server, 25 of 96).
- `009e374ab`: a zero under a `path`, with every file read and no warning, runs a project-wide search (5 s bound, same predicate) and adds `found_elsewhere` and one line of text naming the files that hold the name. A pointer, not a completeness warning; a failure or a timeout leaves the bare zero as it was (the 229 bare zeros, 75 of them followed by a hit elsewhere). Tested with a mock language server and result_caps only: not run on the full gate, not seen on a live server, and its effect on the calls after a zero is not measured.

**Still open:**
- A zero for an existing `path` that holds no match: built in `009e374ab` (see Landed). What stays open is to read its effect: the next calls after such a zero, in rows from a build that holds it.
- Every tool that emits a `completeness_warning` now records a cause. What remains is to read it: the missing-path and no-server counts in new rows, which need rows written by a build that holds the fixes and a few days of calls.

**Cause recorded 2026-12-04 (not pushed):** `tool_calls.completeness_cause` (`6084c4086`, `47466bba8`, `82f8f1fa2`, `d23d76254`, `31cf39868`, `740d8fada`) holds the cause a tool gave for its warning, through a fourth task-local sink beside `observed` and `attribution_outcome` (`src/usage/completeness_cause.rs`). `symbols` writes `no_server`, `server_failed`, `walk_incomplete`, `search_cut`. `references` writes `index_cold`, `lsp_sparse`, `scan_incomplete`, `call_sites_exceed_refs`. `call_graph` writes `scan_incomplete` and `hops_unanalyzed`. `grep` writes `glob_starved`, `binary_only`, `walk_incomplete`, `hidden_skipped`, `gitignored`. `tree` writes `hidden_skipped`. `edit_code` writes `rename_declaration_only` and `removed_still_named`. NULL is no warning, a tool that names no cause yet, or a row from before the column. Query: `SELECT completeness_cause, COUNT(*) FROM tool_calls WHERE tool_name IN ('symbols','references') AND completeness_cause IS NOT NULL GROUP BY 1`.

**Checked on real rows 2026-12-04:** after a server restart onto a build that holds the column, 9 rows of `symbols`, `references` and `grep` (rows 545349 to 545367) agree with the delivered text: the 2 warned rows carry a cause (`no_server`, `glob_starved`), the 7 unwarned rows carry none. A sample of 9 shows two of the causes working in a live server; the other causes have unit tests only.

**Gate 2026-12-04, on `740d8fada`:** `./scripts/gate.sh` exit 0 on fmt, clippy, `--no-default-features` (14,394 tests) and default features (14,495 tests). Two earlier runs were red for reasons outside these commits: peer changes in `librarian::adapter` and `tools::onboarding`, and one line pin of `result_caps` that these commits did move and `571a17ce9` fixed.
