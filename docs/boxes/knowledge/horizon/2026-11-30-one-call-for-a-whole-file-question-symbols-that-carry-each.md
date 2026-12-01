---
kind: entry
status: open
title: 'One call for a whole-file question: symbols that carry each symbol''s reference count (or its callers), so a script stops fetching the second lookup symbol by symbol'
created: 2026-11-30
entry_kind: idea
log:
- '2026-11-30 open created codescout:4aeeff76-6307-4a32-9bea-c0cf4ee12151'
source: claude-plugins session claude-plugins-b9; measurements in claude-plugins docs/boxes/codemode/codemode (facts of 2026-11-30)
status_since: 2026-11-30
when: next
---

**What:** a way to ask codescout one question over a whole file or folder that today takes one lookup per symbol. First candidate: the `symbols` overview (path only) carries, for each symbol, the number of its references, for example a new argument `with_references: true` that adds a count, or a count of callers, to every row. The name is a placeholder; the shape is the point: one call returns "every symbol of register.ts with its span and its reference count".

**Why (measured in claude-plugins, 2026-11-30, Code Mode, Haiku and Sonnet, n=3 per cell):** the tasks that join a symbols result with a second lookup cost the most scripts: H (Function symbols longer than 20 lines, plus the lines that mention each) Haiku 11.0, Sonnet 14.0 scripts per run; K (the Function used the most, by name, span and count) Haiku 17.0, Sonnet 20.3; against 6.0 to 9.3 for symbols alone (C) and 5.3 to 6.7 for two greps (I). The scripts went to probing the shape of symbols, parsing its prose, and then asking the second question piece by piece: 13 to 16 read_file calls on a buffered handle in two Sonnet K runs, 22 references calls in one Haiku K run. Every answer was right; the cost is calls, not correctness. No agent could ask the whole-file question in one call.

**Parameters today (describeTool, 2026-11-30):** symbols takes name, exact, path, kind, include_body, depth, include_docs, force_mode, detail_level, offset, limit, time_budget_ms, scope, workspace; references takes symbol, path, offset, limit, scope, workspace. There is no reference count on a symbols row.

**To check before building:** (1) the cost of a reference count per symbol (one LSP references request per symbol: a file of 43 top-level symbols and 171 with children; limit it to top-level symbols or a given kind); (2) whether the same result is better as one tool (for example a "call_graph" overview) than an argument; call_graph exists (src/tools/symbol/call_graph/mod.rs) and may already hold the counts; (3) the output form: with the structuredContent experiment (this box) the row would be an object with a count field; in prose, a column.

**Measured with a prototype (2026-11-30, claude-plugins box codemode/codemode, facts fcaa828d and 2da93edc).** A mod-registered tool `file_overview` (symbols plus one references call per top-level symbol, returning kind, start, end, span and exact uses) was run on tasks H, K, L, n=3, Haiku. With the tool named in the prompt: scripts 16.7, 16.0, 15.7 fell to 5.0, 2.7, 2.7 and input tokens 497K, 458K, 452K fell to 138K, 94K, 93K, all answers correct. With only the server named and the new description: adoption 6 of 9 (Haiku) and 9 of 9 (Sonnet), Haiku scripts 7.3, 7.3, 10.0. Agents still re-counted uses with grep in the forced arm, so the count must be trusted by the description ("exact, do not recount"). The count costs one references request per symbol (736 ms for a file with 22 top-level functions). Decision still open: argument on symbols or one tool; check call_graph first.

**Discovery of the tool (same prototype, claude-plugins facts 2da93edc, 583e875c, ec3e88aa).** Adoption of the whole-file tool in 18 runs per arm (Haiku and Sonnet, tasks H, K, L, n=3): nothing named 2, only the server named 15, one start-hint sentence added to the subagent prompt by a mod 18. Haiku scripts per run (H, K, L): 14.0, 9.3, 22.7 with nothing named; 7.3, 7.3, 10.0 with the server named; 6.7, 6.0, 6.7 with the hint. The description alone did not surface the tool; one sentence in the brief did. The SubagentStart pointer of codescout-companion is the channel for that sentence; a symbols argument would need no sentence beyond the symbols description.

**Cost of the count (measured 2026-11-30 through the mod, which runs one references request per top-level symbol with 6 in parallel; csa on claude-plugins).**

| file | symbols | symbols alone | rows without uses | rows with uses |
|---|---|---|---|---|
| register.ts | 43 | 266 ms | 397 ms, 3059 chars | 2639 ms, 3446 chars |
| hook_helpers.py | 19 | 796 ms | 829 ms, 1596 chars | 1763 ms, 1769 chars |
| consolidate.py | 55 | 228 ms | 624 ms, 4275 chars | 3311 ms, 4771 chars |

The count adds about 1 to 2.7 s to a file of 19 to 55 symbols (roughly 50 ms per symbol) and about 10 to 15 percent to the output (about 9 characters a row). Decision: `with_uses` is on by default and `with_uses=false` skips the references pass for a caller that wants the rows only. A native pass inside codescout can reuse one LSP session, so the figures above are an upper bound. call_graph does not replace it: it takes one symbol per call and counts call edges, not references (call_graph on fmtCall gave the 8 callers, equal to references, but a constant or a type would give none).

**Correction (2026-11-30).** The script counts quoted in the measurement paragraphs above are twice the real ones (claude-plugins box codemode/codemode, entry "Scripts per run were counted twice"); the ratios, the token figures and the adoption counts stand.

The halved figures that entry gives (Haiku, the prototype tasks H, K, L, n=3): without the whole-file tool 8.4, 8, 7.8 scripts per run; with the tool named in the prompt about 2.5, 1.3, 1.3; with a start hint about 1.7 to 3.5. The figures for the other cells (H 11.0 and 14.0, K 17.0 and 20.3, C 6.0 to 9.3, I 5.3 to 6.7) are halved the same way; that entry does not list them one by one. It did not recheck the nested call counts and the error counts, which may be doubled too. The finding "many scripts for few calls" in its discovery pass is weaker than first written (6 real scripts for 3 calls, not 11). The reasoning of this entry (a script that joins two lookups costs a script per symbol) does not depend on the absolute count.

**Test:** the baseline tasks H and K (and C, I) on two models, n=3, in claude-plugins docs/boxes/codemode/codemode; a build with the new argument is compared on the same tasks: scripts per run, shape probes, number of per-symbol calls.

**Native cost of the count, measured against the real server (2026-11-30, codescout 14ed5527d, rust-analyzer warm, a shared machine with other sessions running).** Method: an MCP stdio client calls `symbols(path, depth=0)`, then `references` once per top-level symbol (impl blocks and modules skipped) and times each call. The first `references` call on a cold server waited 45 s and returned a partial answer, so a warm-up call comes first. Scripts: the session scratchpad (`mcpclient.py`, `measure.py`).

| file | top-level symbols | references (sum) | `references` total | median per symbol | slowest symbol | rows with a warning |
|---|---|---|---|---|---|---|
| src/tools/output.rs | 4 | 107 | 0.8 s | 199 ms | 280 ms | 1 |
| src/tools/symbol/call_graph/mod.rs | 13 | 59 | 2.0 s | 115 ms | 588 ms | 3 |
| src/tools/symbol/symbols.rs | 29 | 185 | 3.3 s | 102 ms | 309 ms | 7 |
| src/agent/mod.rs | 29 | 681 | 15.0 s | 124 ms | 9.5 s | 3 |
| src/tools/core/types.rs | 52 | 2092 | 42.7 s | 106 ms | 16.6 s | 5 |
| src/server.rs | 48 | 217 | 37.3 s | 133 ms | 30.1 s | 8 |
| src/tools/mod.rs | 44 | 1431 | 427 s | 1857 ms | 30.4 s | 1 |
| scripts/measure/judge.py | 100 | 30 | 65 s | 219 ms | 45.0 s | 41 |
| bundled/file-provenance.py | 60 | 0 | 15 s | 258 ms | 1.0 s | 20 |
| scripts/measure/observability.py | 45 | 0 | 9 s | 248 ms | 0.7 s | 20 |

What the numbers say:
- The symbol count does not predict the cost: symbols.rs and agent/mod.rs both have 29 symbols and cost 3.3 s and 15 s. A threshold on the symbol count (the operator's first idea) therefore picks the wrong files.
- The cost is not a fixed time per reference either. It is about 20 ms per reference for the first five files and about 300 ms for tools/mod.rs. One call can reach 30 s or 45 s, which is the settle wait of the language server. The tail dominates: one symbol took 30 s of the 37 s of server.rs.
- The count is not reliable for every row. A warning ("LSP returned 0 references outside the definition file") appeared on 1 to 8 rows of each Rust file. On the three Python files the count was 30, 0 and 0 for 100, 60 and 45 symbols, with a warning on 41, 20 and 20 rows. Not verified: whether the Python server needed a warm-up of its own, which the script did only for Rust.

**Consequence for the design (proposal, not decided).** A budget in time, not a threshold on a count: the pass counts in order until a budget of about 1.5 to 2 s is spent, and a row it did not reach carries `uses: null` with one line that says the count was skipped for budget. A row whose answer carried the warning carries `uses: null` too (the number would be wrong), not 0. The budget must cut a call in flight, because one call can last 30 s. `with_uses=false` stays as the switch for a caller that wants the rows only. Open: the budget value, and whether a native pass that only counts is cheaper than the `references` tool (not measured).

**What the `references` tool adds, and what rust-analyzer alone costs (2026-11-30).** Code read (`src/tools/symbol/references.rs`, `src/lsp/client.rs`): each `references` call fetches `document_symbols` again, sends the LSP request (an empty answer is re-asked every 200 ms for 1 s warm, 5 s cold), reads each reference's whole file for its context line, runs a call-hierarchy cross-check (up to 5 s) and, when no reference is outside the file, a text scan of the project. A counting pass needs none of the last four. Measured with a script that talks to rust-analyzer directly (`ra_direct.py` in the session scratchpad; the server was quiescent after 46 s; `includeDeclaration` true; the same top-level symbols):

| file | symbols | direct LSP total | median | slowest request | the `references` tool total (table above) |
|---|---|---|---|---|---|
| src/tools/output.rs | 4 | 10.7 s | 1.4 s | 7.8 s | 0.8 s |
| src/tools/symbol/symbols.rs | 29 | 1.6 s | 7 ms | 1.1 s | 3.3 s |
| src/agent/mod.rs | 29 | 12.6 s | 31 ms | 9.1 s | 15.0 s |
| src/tools/core/types.rs | 52 | 32.7 s | 41 ms | 9.8 s | 42.7 s |
| src/server.rs | 48 | 83.1 s | 6 ms | 81.7 s | 37.3 s |

Reading: the tail belongs to rust-analyzer, not to the tool. Medians are 6 to 41 ms; one request can take 8 to 82 s (the first request on output.rs took 7.8 s although the server reported quiescent). Dropping the tool's extra steps saves about 20 to 50 percent on files without a slow symbol (symbols.rs, agent/mod.rs, types.rs) and changes nothing for the tail. The two runs differ per file because the machine is shared and rust-analyzer's work is lazy; one run each, so the table gives orders of magnitude, not exact ratios. So a native counting pass does not remove the need for a time budget that cuts a request in flight. Not measured: the slow symbols' names; tools/mod.rs (the script stopped on a file with no top-level symbol after my filter); a second run on a warm cache.

**Decision (operator, 2026-11-30): the budget and the shape of a missing count.** Reversible; it changes when the first build measures otherwise.
- `symbols` on a file counts `uses` for the top-level symbols in source order until a budget of 2 s is spent. A request in flight is cut at the budget, not awaited: one request can last 8 to 82 s. `with_uses=false` skips the pass.
- A row whose count is missing (budget spent, or the answer carried the warning "0 references outside the definition file") has `uses: null`, never 0. One line at the end of the output says why, for example "uses counted for 18 of 29 symbols, budget 2 s spent". A row does not carry its own reason.
- Why 2 s: files without a slow symbol cost 1.6 s (rust-analyzer alone) to 3.3 s (the `references` tool) for about 30 symbols, so 2 s covers the common file and cuts the tail. Rejected: 1 s (more files lose rows), 5 s (a `symbols` call that waits 5 s), a threshold on the symbol count (it picks the wrong files: two files of 29 symbols cost 3.3 s and 15 s).
- Left open for the build: which counting call the pass uses (the LSP request alone, or the `references` tool), the per-language behaviour (the three Python files returned 30, 0 and 0 with warnings, so Python rows are `null` until a warm Python server is shown to answer), and the check that `null` rows do not make agents re-count with grep.

**Built (2026-11-30, commit ee3f79832), and where it deviates from the decision.** The pass is `src/tools/symbol/overview_uses.rs`. It uses the LSP `references` request alone, not the `references` tool, so it skips the call-hierarchy cross-check and the text scan. It subtracts the declaration from the answer. Modules and `impl` blocks carry no field. A file served from tree-sitter carries no `uses`. A cold server gave `uses=?` on all 7 rows of one file, and a second call gave numbers on all 7 (checked through the MCP server on rust-analyzer; the numbers were not compared with `references` row by row).
- Deviation 1: the rule "a warning gives `null`" is not built. The pass does not see the warning "0 references outside the definition file", because the LSP request alone does not run the text scan. A row whose answer holds only the declaration gets `uses=0`. A row whose uses are all in the same file may be undercounted. Fixing this needs the zero-external check of the `references` tool, which costs more per row.
- Deviation 2: an empty answer or a failed request gives `null`, and the pass goes on to the next row. The decision named only the budget and the warning as causes of `null`.
- Still open: Python (rows may read `uses=0` where the real count is higher), a repeat of the ten-file measurement with the built pass, and the check that `uses=?` rows do not make agents re-count with grep.

**Parallel requests (2026-11-30, commit cfb752ff7).** The pass now keeps up to 8 `references` requests open (`MAX_IN_FLIGHT`) under one shared deadline of 2 s, in source order, replacing the one-at-a-time loop. Reason: with source order, one slow symbol spent the whole budget. A direct run against a quiescent rust-analyzer (script `ra_parallel.py`, one run per file) answered 28 of 29, 28 of 29, 47 of 52 and 47 of 48 requests within 2 s when all were sent together, and the total time did not fall (10, 10, 13 and 95 s), because the slow request stays slow. The same test sequentially gave 2 of 29 and 5 of 52 within the same window.
- Through the MCP server with the built binary, one run per file: `output.rs`, `call_graph/mod.rs` and `symbols.rs` are counted in full (0.4 to 1.5 s, then 0.2 to 0.4 s). `agent/mod.rs` gives 5 and 1 of 29, `types.rs` 12 and 12 of 52, `server.rs` 4 and 9 of 48. So the gain is clear for small files and far below the direct run for large ones.
- Not explained: why the server run falls short of the direct run. Untested guesses: the shared rust-analyzer is busy with other sessions' builds; each request pays `did_open`, `resync_all_drifted` and the 200 ms re-ask of an empty answer. Python gave 139 of 146 on `judge.py` once and 0 of 146 the next call, and 0 of 60 on `file-provenance.py` in 53 ms; those rows show `uses=?` with the line "the language server gave no answer", never 0.
- A module-only file (`src/tools/mod.rs`, 44 modules) has nothing to count and costs 38 ms.
- Build note: an unboxed stream made rustc fail with "implementation of `Send` is not general enough"; `count_uses` returns a `BoxFuture` and builds the futures in a `Vec` first.

**A hung head row shut the window (2026-12-01, commit b9be42938).** The gap on large files had a cause: `buffered(8)` keeps a finished row in its window until every row before it is delivered, so one hung row at the head filled the window and the rows beyond it were never asked. The fix is `buffer_unordered(8)` with the row index, sorted at the end. A unit test with a hung first row and `MAX_IN_FLIGHT + 4` rows failed before (7 counted, 4 `Unknown`) and passes after. Through the real server (own process, fresh `rb.sh` build, one or two runs per file): `types.rs` 12 of 52 became 46 and 47 of 52; `agent/mod.rs` gave 28 of 29 on the first run and all on the second (0.98 s); `server.rs` gave 34 of 48 on both runs, where the run before the fix gave 47 of 48.
- Not explained: the fall of `server.rs` from 47 to 34. It may be slow requests of the shared rust-analyzer or load from the other sessions on the machine; one run per condition cannot tell. Not a proven regression and not proven noise.
- Not run at that commit: the full gate; only the `overview_uses` tests and `rustfmt --check`. The gate ran later and was green (see the next paragraph for the final run).
- Follow-up on `server.rs` (2026-12-01, fresh server process per run, scripts `measure_uses.py` and `missing_rows.py` in the session scratchpad, not committed): 12 processes in a row gave 47 of 48, and the one row without a number was `run` every time. That is the plateau: one very slow request, as in the direct rust-analyzer run. The 34 of 48 case appeared in 4 of about 22 processes after the fix, all in the earlier runs, and in neither of the last 12. Not reproduced; its missing rows are not known (my first script lost rows, so its one name is no evidence). Cause unknown; load, rust-analyzer state and chance are all untested. Within one process both calls gave the same number, so it varies between processes, not between calls.

**The cold start says so (2026-12-01, commit e49aa7f1f).** Right after a server start a depth 0 overview gives `uses=?` for many rows (the peer saw 0 of 45 on the first two calls; I saw 37 of 52 on the first call of `types.rs`). Read in code: `LspClientOps::cold_start_window_open()` is true for 5 minutes after the client starts, and inside it `references` re-asks an empty answer for up to 5 s per row, which the 2 s budget cuts, so the rows stay `Unknown`. The note used to say only "the 2 s budget is spent". Now `UsesPass.warming` carries the window, and the note ends with "the language server is still starting, so call again in a few seconds" while it is open; a warm server gets the old note. Three tests: the cold note (red before the change), the warm note without the text, and a complete pass with no note. The full gate is green (14680 lean, 14780 default).
- Not measured: whether an agent that reads the note asks again instead of counting with grep. The note gives the reason and the step, but only a run of agents, for example with the peer, can show the effect.
- Not done: no wait or warm-up call; the budget stays 2 s, so a call right after a start still returns partial numbers.

**Depth 0 as the default of a single-file overview (2026-11-30, commit 3819098d0).** A peer session (claude-plugins, box codemode) measured subagents on `codescout-companion/hooks/register.ts` (45 symbols; Haiku and Sonnet, n=5 per model and task, three tasks): the default overview (depth 1) printed the children and stopped at "showing 32 of 45", and agents re-read it with depth 0. Depth 0 as the default cut input tokens 36 to 67% against `uses` off and 41 to 60% against the shipped default with `uses` on; 29 of 30 answers were right. Built: a single-file `symbols` overview lists top-level symbols with their `uses`, and `depth=1` adds the children; the directory and glob overviews keep depth 1. Measured by the peer, not by me; I did not reproduce it.
- Open, from the same peer: right after a server restart a depth 0 overview of the 45-symbol file counted 0 of 45 uses in the first two calls (2.2 s, "the 2 s budget is spent") and 45 of 45 from the third. A subagent of a fresh session meets `uses=?` and may fall back to grep. The cold case is not measured in runs.
- Confirmed on the real server by the same peer (2026-11-30, build with 3819098d0, language server warm, plain prompt, 30 runs, tasks C, H and K, Haiku and Sonnet, n=5 per model and task): 26 to 65% fewer input tokens than the shipped default before, and 30 of 30 answers right in content. Mean input tokens: C Haiku 124K, Sonnet 76K; H 153K, 187K; K 289K, 169K (before: 233K, 219K; 374K, 253K; 406K, 291K). The result matches the hook simulation within the noise of n=5. Not measured by the peer: the cold start and the large files (`agent/mod.rs`, `types.rs`, `server.rs`). Their entry: `docs/boxes/codemode/codemode/2026-11-30-the-real-depth-0-default-of-symbols-3819098d0-26-to-65-cheaper-than-the.md` in claude-plugins. Their numbers; I did not reproduce them.
