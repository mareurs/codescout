---
kind: entry
status: promoted
title: 'v2 order: answer the product question with a code-intel profile and two evals before any crate split'
closed: 2026-12-08
created: 2026-12-05
entry_kind: decision
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-08 open -> promoted codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
---

**What happened or what I chose:** Accepted by the operator on 2026-12-05, after an import count of `src/` (the method is below).
- Build `--profile code-intel` as a tool-registration filter in the server: one binary, with no crate split. It does not exist today (`grep` for `code-intel` in `src/` finds 0 matches).
- Run the Stage 4b hard-task eval (`bare` against `--profile code-intel`) and the outside-repository box run ([[2026-12-04-validation-backlog-stage-4b-hard-task-eval-non-codescout-box]]).
- Choose crate boundaries only after both results. The 5-crate DAG of the blueprint (§7.1) waits.

**Context:** In 30 days of `claude-code` use in this repository, I/O tools made 87.8% of MCP calls and code-intel about 7-9% (`symbols` 6.9%, `call_graph` 0 calls in the last 7 days). By an approximate count, `librarian` + `cli` + `memory` hold about 102k production lines, the code-intel core (`ast`, `symbol`, `lsp`, `retrieval`) about 14.6k, and `tools` about 36.8k. Method: every `.rs` file under `src/` whose name holds neither `test` nor `probe`, cut at its first `#[cfg(test)]`, so the counts are lower than the blueprint's. Nobody has measured compile time, and no second consumer uses a code-intel crate alone. A split chosen now assumes the answer that the eval gives.

**Alternatives considered:**
- Split first, in the blueprint's order. Rejected: weeks of work that the eval can prove wrong.
- Never split. Not rejected; the two evals decide it.

**Consequences:** Easier: the eval can run within days. Harder: a runtime filter keeps the 47 MiB binary, so binary size is not part of the test.

**Change scenario absorbed:** the eval kills code-intel, or it moves code-intel to the centre of the product; either way no crate boundary was drawn in the wrong place.

**Revisit when:** the Stage 4b eval or the outside-repository box run reports.

**Confidence:** high.

**Scope:** Covers the order of the v2 structural work. It does not cover the code-intel latency fixes (`references`, `did_open`), which run in parallel, nor the box read contract.

**Unanchored:** an ordering decision.

**Revisit 2026-12-06 (the filter existed):** The "it does not exist" claim above came from a grep for the planned name. The filter was already there: `codescout start --only-tool <name>` / `--exclude-tool <name>` (`src/main.rs`, `CodeScoutServer::select_tools`) filters the advertised and the callable tools. No `--profile` flag is built; it would be a second way to select tools. The Stage 4b code-intel arm runs `codescout start` with `--only-tool` for `read_file`, `symbols`, `references`, `symbol_at`, `call_graph`, `edit_code`, `search_by_description` (operator's choice, 2026-12-06). `read_file` is in the set because it is the only reader of an `@tool_*` buffer: without it, a result above about 9 KB is a dead end (probed on the installed binary). `tools/list` for that set: 7 tools, 12,219 bytes (6 without `read_file`: 10,409 bytes; the full list: 18 tools, 27,824 bytes). Commit 7e1c0a3f0 cuts codescout's own prose to the served tools (instructions, status lines, auto-delivered guides), so the arm is not told to use tools it lacks. Two arm conditions are not codescout code: `CODESCOUT_GUARDS` unset is already `Permissive`, and the companion's hard-deny hooks are a setting of the eval harness. Recon: [[2026-12-06-carbon-migration-the-code-intel-profile-filter-already]].

**Why it matters later:** It replaces steps 3 and 4 of the handover order ([[2026-12-04-handover-index-v2-architecture-review-four-subagent-audits]]) and puts [[2026-12-07-box-v2-is-deferred-kind-traits-leaf-and-composite-boxes]] behind the evals.

## Closed

**Promoted to:** knowledge/adr, entry 2026-12-08-v2-order-answer-the-product-question-with-a-code-intel.
