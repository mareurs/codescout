---
kind: entry
status: fixed
title: call_graph on a cold language server has no time bound, so its first call ends at the 60 s tool timeout with no result
closed: 2026-11-26
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-26 open -> fixed codescout:3cd6fb7f-6114-4f00-ab36-14fac1c335e4'
severity: medium
status_since: 2026-11-26
unverified: The live check is two runs on one machine; call 1 ended at the budget in both (55.1 s and 55.0 s). The seed document_symbols wait before the walk has no bound of its own. Why rust-analyzer cancelled the requests at 42.7 s in the first debug run and which progress token stayed open are NOT shown. The wait of the 3 hops is bug d90f74144f1022c7.
---

## Summary

The first `call_graph` call on a language server that is still loading its workspace ends at the 60 s tool timeout and returns no result. The sibling tool `references` bounds the same situation so that it fits inside the tool timeout. `call_graph` has no such bound. Reproduced three times on 2026-11-18 and 2026-11-19, each time on a fresh linked worktree whose server the call itself started.

## Symptom (Effect)

`call_graph(symbol="lsp_root_for", path="src/util/path_security.rs", direction="callers")` as the first call on a fresh worktree server answers `isError` after 60.1 s: `Tool 'call_graph' timed out after 60s. Increase tool_timeout_secs in .codescout/project.toml if needed.` No edges are returned. The calls after it take 26 to 41 s and then 0.5 to 6 s:

| run | start | binary | load | log level | call 1 | call 2 | call 3 | calls 4 to 7 |
|---|---|---|---|---|---|---|---|---|
| 1 | 2026-11-18 18:03 | not recorded | 58 | info | 60 s, timeout | 40.8 s | 37.0 s | 5.6 s each |
| 2 | 2026-11-19 09:00 | built 08:55 | 34 to 48 | info | 60.1 s, timeout | 41.0 s | 40.7 s | 5.6, 6.0, 5.6, 5.6 s |
| 3 | 2026-11-19 09:43 | built 09:41 | 28 to 47 | debug for `codescout::lsp` and `codescout::tools` | 60.1 s, timeout | 26.7 s | 0.5 s | 0.5, 0.5, 0.5, 0.6 s |

Runs 1 and 2 returned 9 callers in 6 files, marked `ts` (tree-sitter). Run 3 returned 29 edges in 10 files. Only call 1 is comparable across the runs.

## Reproduction

1. `git worktree add --detach <path> HEAD` for a path outside the project, so the worktree has no `target/`.
2. `python3 docs/boxes/quality/probes/files/2026-11-26-how-long-does-a-cold-rust-analyzer-take-to-answer-its-first/probe-mcp-call.py target/release/codescout <path> call_graph '{"symbol":"lsp_root_for","path":"src/util/path_security.rs","direction":"callers"}' 7 8`. The probe starts `codescout start` in the worktree and sends the call seven times, 8 s apart. Set `RUST_LOG='info,codescout::lsp=debug,codescout::tools=debug'` for the debug log; the server log is `/dev/shm/mcp_call_<pid>.stderr`.
3. Remove the worktree with `scripts/worktree-remove.sh --stop <path>`.

Each run starts a server of about 5 GB; start one only with more than 12 GB available.

## Environment

Linux, rust-analyzer 1.99.1 behind the codescout mux, `target/release/codescout` as above, this repository (about 6,700 files). Machine load 28 to 58 during the runs.

## Root cause

Established for call 1, from the debug log of run 3 and from the code:

- `call_graph` asks the language server for `callHierarchy/incomingCalls`. `LspClient::request` retries a transient error up to 10 times in the cold-start window, with a delay of 3 s times the attempt number (165 s of delays alone) and up to 30 s per attempt (`src/lsp/client.rs`, comment above `MAX_RETRIES_COLD`). The default tool timeout is 60 s.
- `references` bounds this: `FIRST_CALL_SETTLE_WAIT` 45 s, `CALL_HIERARCHY_BOUND` 5 s and `TOOL_TIMEOUT_MARGIN` 5 s (`src/tools/symbol/references.rs`), and the test `the_first_call_wait_and_the_cross_check_fit_under_the_default_tool_timeout` pins their sum under the tool timeout. A grep shows these constants are used only in `references.rs` and its tests.
- `call_graph` (`src/tools/symbol/call_graph/` and `src/tools/symbol/call_edges/`) has no deadline tied to the tool timeout. The only budgets there count scanned files, and the one `busy_timeout` belongs to SQLite.

Corrected 2026-11-19 after reading the whole debug log (the first version of this section said the error code was not in the log, and it is): the failed requests got `LSP error (code -32801): content modified` at 07:44:18.77, 42.7 s after the call started. That is rust-analyzer cancelling requests in flight; the `retrying` lines come 3 s later, after the retry delay. The walk had made real progress before that: `documentSymbol` answered with symbols at 6.3 s, and `incomingCalls` answered with data (4186 and 5060 bytes) at 07:44:02 and 07:44:03. The tool timeout discarded all of it.

NOT established: why rust-analyzer cancelled the requests at 42.7 s (a workspace reload is likely, not checked); what calls 2 and 3 wait on in runs 1 and 2 (about 40 s each; `PROGRESS_CEILING` in `src/lsp/progress.rs` is 40 s, which matches in size: the tree-sitter fallback calls `references`, which re-asks a `null` answer while the server reports progress, up to that ceiling; not shown to be the cause); and what call 2 of run 3 waits on during 21 s with no log line.

## Evidence

Server log of run 3 (times UTC, call 1 starts 07:43:36.09):

- `07:43:36.25 LSP initialized in 148ms (language: rust, reason: new_session)`: the start itself is fast.
- `07:44:18.77` three lines `lsp response error error=LSP error (code -32801): content modified` for `callHierarchy/incomingCalls`, 42.7 s after the call started: three requests in parallel.
- `07:44:21.77` three lines `LSP transient error, retrying 1/10: callHierarchy/incomingCalls (cold_start=true)`, after the 3 s retry delay.
- `07:44:35.43` three lines `retrying 2/10`.
- `07:44:36.14 Tool 'call_graph' timed out after 60s`, `tool_done duration_ms=60048 ok=false`. A third attempt, after a 9 s delay, had not run.
- Call 2, 07:44:44.17 to 07:45:10.79 (26.6 s): `documentSymbol`, six `prepareCallHierarchy` and six `incomingCalls` answered within 0.5 s, the `incomingCalls` ones with `response_bytes=2` (an empty array). Then no log line from 07:44:44.68 to 07:45:05.69, then a burst of `$/progress` notifications, then the answer.
- Calls 3 to 7: `duration_ms` 421 to 511.

Run 2's server log (info level) shows the same call 1 and calls 2 and 3 at 40 976 ms and 40 709 ms.

## Hypotheses tried

- A cached empty answer causes `0 edges`: refuted. `EdgeCache::store_resolution` returns early on an empty set, and the silent `0 edges` did not reproduce.
- The retry delay alone explains calls 2 and 3 of runs 1 and 2: not shown. Their 40 s does not match the cumulative delays (3, 9, 18, 30, 45 s).

## Fix

Committed in `4bd546161` (`experiments`), 2026-11-19. `CachedResolver` has a `deadline`: the call's start plus the tool timeout less `TOOL_TIMEOUT_MARGIN` (the same 5 s margin `references` uses), as a tokio instant. `one_hop_at` runs `resolve_one_hop` under `timeout_at(deadline, ...)`. On expiry it returns the `RecoverableError` that `analysis_failures` already records, so the result's warning names the hop (`call_graph could not analyze N hop(s) — `seed` direction=callers: the call ran out of time waiting for the language server — hint: ...`), the levels already resolved are kept, and nothing empty is cached. `ToolContext::tool_timeout` reads `tool_timeout_secs` once, for `call_graph` and `references`.

Why this shape: `bfs` runs one level at a time and the hops of a level in parallel, so a deadline inside the hop keeps every finished level and needs no change to `bfs`. A hop that ends this way adds no edges, so the answer can be partial: its warning says so.

Not done: the seed `document_symbols` wait at the start of `call` has no bound of its own beyond the language server's 40 s ceiling; and the tree-sitter fallback is not tried for a hop that ran out of time. A pre-warm at activation (`27af4712c`) covers the project root only; a linked worktree's server starts on the first call that touches it.

## Tests added

- `a_hop_still_waiting_at_the_call_deadline_is_ended_and_reported` (`src/tools/symbol/call_graph/mod.rs`, paused clock): a mock whose call hierarchy answers after an hour, a deadline of 55 s; the hop must end by 56 s with no edges and the reason in `analysis_failures`. Before the fix it failed with `the hop ran on to 3600s, past the call's deadline of 55 s`.
- `call_graph_ends_at_its_budget_and_says_why_when_the_language_server_is_slow` (same file, real clock, project `tool_timeout_secs = 6`): the call must end inside 10 s with `completeness_warning` naming `seed` and the language server. Before the fix it failed with `the call outlived its budget`.

Gate on the fix, 2026-11-19: format, clippy and Python green; default lane 11784 passed in the second run (the first run had one red, `cli::cutover::tests::build_from_a_project_below_the_git_root_builds_the_git_roots_catalog`, a refusal after 0.5 s from a 250 ms write-lock budget, which passed alone); lean lane 11688 passed on disk after a linker `Bus error` in the RAM-backed build tier.

## Workarounds

Ask again after about a minute: a second call took 26.7 s in run 3 and gave a full answer. Or run a cheap per-file call first (`symbols` on the file) so the server has loaded before `call_graph` runs; not measured.

## Resume

Live check, 2026-11-19, rebuilt binary (built 19:55:23, after `4bd546161`), fresh detached worktree, `docs/boxes/quality/probes/files/2026-11-26-how-long-does-a-cold-rust-analyzer-take-to-answer-its-first/probe-mcp-call.py` with `call_graph` `lsp_root_for` `callers`, 7 calls, script `run_cg_fixcheck_20261119.sh`:

| call | took | result |
|---|---|---|
| 1 | 55.1 s | `isError: false`; warning `call_graph could not analyze 3 hop(s)` naming `get_lsp_client` and `list_overview` (and a third hop cut off by the probe's 400-character limit): `the call ran out of time waiting for the language server` + hint |
| 2 | 40.6 s | 9 edges across 6 files |
| 3 | 14.6 s | 9 edges across 6 files |
| 4-7 | 5.5 to 7.4 s | 9 edges across 6 files |

Call 1 ended at the 55 s budget with a warning and no tool timeout, so the fix does what the tests say on a real server. It does not remove the cold cost: call 2 still waited 40.6 s. Server log: `call-graph-fixcheck-20261119.server.log` (3592 lines, scratchpad of the session, not kept).

Still open: decide whether the seed `document_symbols` wait and a tree-sitter fallback for the hop that ran out of time are worth a change; find what call 2 waits on.

## What calls 2 to 4 of the live check waited on

Read from the debug server log of the live check (`call-graph-fixcheck-20261119.server.log`, scratchpad, not kept):

- Call 2 (40.6 s): after its first second the log holds only `textDocument/references` requests. 600 answers, every one `response_bytes=4` (`null`), at a steady 15 per second. 15 per second is 3 hops that each ask again every 200 ms.
- Call 3 (14.6 s): the same, 15 per second, all `null`. The call ended at 17:59:08.7, one second after 2 `$/progress` notifications at 17:59:07, which fits the 1 s `PROGRESS_DEBOUNCE`.
- Call 4 (5.4 s): the same 3 hops ask `references` every 200 ms, all `null`, for 5 s. That is the 5 s `not_answered_budget` of `request_until_answered`, so those hops wait 5 s on every call even when the server is ready (calls 4 to 7 took 5.4 to 7.4 s).
- In each call 8 hops ran `prepareCallHierarchy`; 3 answered `[]` (2 bytes). A hop with no hierarchy item goes to `resolve_via_ts`, which calls `references()`. That is where the repeated asks come from.
- Call 2 ended at 40.6 s, which is `PROGRESS_CEILING`. `keep_waiting` extends a `null` wait past 5 s only while `progress.busy` is true, so a progress token was open from before 17:58:10 on; the log shows `$/progress` only at 17:58:15 to 17:58:16 (67 notifications) in call 2, and does not print token names.
- Call 2 and call 4 returned the same 9 edges (all depth 1): the extra 35 s of call 2 added no edge that call 4 lacks.

NOT shown: which 3 symbols are the hops that wait (a guess, the `#[test]` functions of `path_security.rs`, is not confirmed: `references` on one of them from the main checkout answered with its own definition, not `null`); which progress token stayed open; why the server answers `null` to `references` at those positions; whether the answer ever turns into data for them (it did not in 54 s of this run). The log does not name the hop's symbol, so the next step is a debug line in `one_hop_at` with the symbol, the `prepareCallHierarchy` answer and the time each hop took.

One run on the warm main checkout (not the probe) gave 53 edges, all `lsp`, and one hop `call` direction=callers: `LSP request timed out after 30s: callHierarchy/incomingCalls`, reported in the warning.

## The 3 hops, named (2026-11-20)

A second live run on a binary with the per-hop debug lines (`3924d249a`) named them: `list_overview`, `get_lsp_client` and `resolve_range_via_document_symbols`, each at col 0 of its declaration (`pub(super) async fn …`), not at its name. The seed `lsp_root_for` itself also had no call hierarchy item in the fresh worktree, and its `references` call took 22.3 s on the cold call. This second defect (wrong position, and 0 edges at depth 2 with no warning) is bug `d90f74144f1022c7`. The earlier guess in this file that the 3 hops were `#[test]` functions is refuted.

## References

- `83450f3ddefa7387`: the cost of the language server of a linked worktree (this bug is a symptom of the same cold start; its Fix section holds the first two runs).
- `d7072ed21959aca1` (archived, `mitigated`): the first navigation call after a post-compact flush pays the cold start. Its caveat says the 60 s timeout was never reproduced with the mux confirmed down. Here the mux was started by the call itself, so this is the same symptom under another trigger.
- `docs/boxes/quality/probes/files/2026-11-26-how-long-does-a-cold-rust-analyzer-take-to-answer-its-first/probe-mcp-call.py`, `docs/PROBES.md`.

## Closed

Fixed in two commits, both on HEAD. `4bd546161` (patch-id 0789c8596f1b093379ba1767151bcbbb55351f18): a hop that waits for the language server ends at the call's deadline (tool timeout less `TOOL_TIMEOUT_MARGIN`) and is reported in `analysis_failures`. `6f02c6583` (patch-id 0f97abff331d91ca0124cd3bbac537d24b7d66e3): the seed's `document_symbols` wait ends at the same deadline and names the scope. Verified 2026-11-26 on HEAD: `a_hop_still_waiting_at_the_call_deadline_is_ended_and_reported`, `call_graph_ends_at_its_budget_and_says_why_when_the_language_server_is_slow` and `call_graph_ends_at_its_budget_when_the_seed_symbols_never_arrive` pass (8 of 8 in `cargo nextest run --lib -E 'test(/call_graph/) and (test(deadline) or test(budget) or test(seed))'`). Not re-run live on a cold worktree since 2026-11-19. Not fixed here, and not this bug: the cold cost itself (call 2 still waited 40.6 s on 2026-11-19; a tree-sitter fallback for a hop that ran out of time is not tried); that cost is tracked by [[2026-11-22-the-language-server-a-linked-worktree-gets-answers-its-first]].
