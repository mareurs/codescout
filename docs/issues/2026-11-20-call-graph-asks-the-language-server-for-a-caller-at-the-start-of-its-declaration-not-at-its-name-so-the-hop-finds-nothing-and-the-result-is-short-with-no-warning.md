---
id: d90f74144f1022c7
kind: bug
status: open
title: 'BUG: call_graph asks the language server for a caller at the start of its declaration, not at its name, so the hop finds nothing and the result is short with no warning'
tags:
- cluster/unclassified
- lsp
- call_graph
- worktree
opened: 2026-11-20
severity: medium
unverified: 'The cause of the position is read from the code and the log; no fix exists and no test has failed on it. NOT shown: that asking at the name position gives these 3 hops their edges in the same fresh worktree (the only comparison was list_overview as a seed on the main checkout); why the seed lsp_root_for has no call hierarchy item in the fresh worktree at its name position (line 1204, col 7); why do_rename (col 4) got an item but 0 callers there. One run on one machine.'
---

# BUG: call_graph asks the language server for a caller at the start of its declaration, not at its name, so the hop finds nothing and the result is short with no warning

## Summary

When `call_graph` walks past depth 1, it locates a caller with `CachedResolver::lookup_pos`. That function takes the position from `workspace/symbol`, which is the start of the whole declaration (`pub(super) async fn …`, col 0), not the name. rust-analyzer gave no call hierarchy item at that position for 3 of 8 callers. Those hops fell back to `references`, which answered `null` every time, so each waited 5 s on every call (40 s on a cold server) and returned 0 edges. The result had no warning, and it held 9 depth-1 edges where the main checkout gave 53 edges to depth 3.

## Class fit

The trait shown is a plausible short answer: the tool returns a graph with no warning although whole levels of it were not resolved. No existing class names a position handed to the language server at the wrong column, so this uses the escape hatch; the nearest classes are false zeros, which this bug differs from because the zero comes from one wrong argument, not from a missing wait.

## Symptom (Effect)

On a fresh linked worktree (`lsp_root_for`, `callers`, 7 calls), the live check of 2026-11-20 gave 9 edges in 6 files, all depth 1, in every call from 2 to 7. None of the calls 2 to 7 starts with a warning. Call 2 took 40.7 s, call 3 24.9 s and calls 4 to 7 5.5 s each. The same call on the main checkout (warm server, `detail_level=full`) gave 53 edges across 12 files, all `lsp`, depth 3.

## Reproduction

1. Make a fresh worktree and run the probe of bug `ab203e25e52bf8c0` with `RUST_LOG='info,codescout::lsp=debug,codescout::tools=debug'` on a binary that contains commit `3924d249a` (the per-hop debug lines).
2. In the server log, grep `call_graph hop resolved` and `prepareCallHierarchy gave no item`.

Script of the run: `run_cg_hoplog_20261120.sh` in the session scratchpad; the server log was `call-graph-hoplog-20261120.server.log` (3828 lines, not kept).

## Environment

Linux, rust-analyzer behind the codescout mux, `target/release/codescout` built 2026-11-20 06:23 (after `3924d249a`), machine load 10.9 at the start.

## Root cause

Read from the code, with the log as evidence:

- `lookup_pos` (`src/tools/symbol/call_graph/mod.rs`) builds the position as `(found.file, found.start_line, found.start_col)` from `workspace_symbols`.
- `LspClient::workspace_symbols` (`src/lsp/client.rs`, lines 1400 to 1444) sets `start_col` to `si.location.range.start.character`, the start of the declaration. The `documentSymbol` path sets it to `ds.selection_range.start.character`, the name. The seed uses the second; a caller reached through tree-sitter edges (`target: None`) uses the first.
- The log shows the first position: `list_overview` line=201 col=0, and 0-indexed line 201 of `list_overview.rs` is `pub(super) async fn list_overview(`; `do_rename` line=826 col=4 is `    async fn do_rename(`. The seed `lsp_root_for` is at col 7, its name.
- At those positions `prepareCallHierarchy` answered `[]` for `list_overview`, `get_lsp_client` and `resolve_range_via_document_symbols`, so `resolve_via_ts` called `references`, which answered `null` (4 bytes) every 200 ms until the 5 s budget, or the 40 s `PROGRESS_CEILING` while a progress token was open.

## Evidence

Per-hop log of the run, times in ms:

| call | hops resolved | hops with no item | slowest hops |
|---|---|---|---|
| 1 | 9 | 4 (seed and the 3 below) | seed 22568 (ok, 9 edges); the 3 hops 31585, `error: the call ran out of time waiting for the language server` |
| 2 | 8 | 3 | the 3 hops 40128, `ok, 0 edge(s)` |
| 3 | 8 | 3 | the 3 hops 24393, `ok, 0 edge(s)` |
| 4 to 7 | 8 | 3 | the 3 hops 5040 to 5045, `ok, 0 edge(s)` |

The 3 hops are `list_overview` (`src/tools/symbol/list_overview.rs:201:0`), `get_lsp_client` (`src/fs/mod.rs:500:0`) and `resolve_range_via_document_symbols` (`src/symbol/query.rs:609:0`). The other 5 hops finished in 3 to 32 ms with `ok, 0 edge(s)`, including `do_rename`, `do_remove` and `scan`, which have callers on the main checkout.

Controlled comparison on the main checkout: `call_graph(symbol="list_overview", path="src/tools/symbol/list_overview.rs", direction="callers", max_depth=1)` gave `call → list_overview (depth=1, lsp)`. The seed position is the name, so the same symbol has a caller when asked at the name.

## Hypotheses tried

- Hypothesis: the 3 hops are the `#[test]` functions. Refuted: the 3 hops are `list_overview`, `get_lsp_client` and `resolve_range_via_document_symbols`.
- Hypothesis: the wait is a progress token that stays open. Partly shown: call 3 ended 1 s after 2 `$/progress` notifications; the token itself is not named in the log.

## Fix

Not made. Candidates, none tried: take the name position (the selection range) for a hop found through `workspace_symbols`, for example by one `documentSymbol` call on its file; or have the walk say in the warning which levels it did not resolve. Open question for the design: should a hop with no call hierarchy item wait on `null` references at all, since the waits shown here never produced data.

## Tests added

None.

## Workarounds

Ask `call_graph` with a seed that is the symbol of interest, or use `references` on each caller.

## Resume

1. Write a failing test: a mock server that gives a call hierarchy item only at the name position, and a caller found through `workspace_symbols` at the declaration start; the hop must reach the name.
2. Find out why the seed `lsp_root_for` has no item at its name in the fresh worktree.
3. Decide whether a hop that waited and found nothing should add a warning.

## References

- Bug `ab203e25e52bf8c0` (the call-level time bound, fixed in `4bd546161`); the per-hop debug lines are `3924d249a`.
- `src/tools/symbol/call_graph/mod.rs` `CachedResolver::lookup_pos`, `src/lsp/client.rs` `LspClient::workspace_symbols`, `src/tools/symbol/call_edges/resolver.rs` `resolve_via_ts`.
