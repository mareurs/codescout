---
id: d90f74144f1022c7
kind: bug
status: fixed
title: 'BUG: call_graph asks the language server for a caller at the start of its declaration, not at its name, so the hop finds nothing and the result is short with no warning'
tags:
- cluster/unclassified
- lsp
- call_graph
- worktree
closed: 2026-11-20
opened: 2026-11-20
severity: medium
unverified: 'The caller-position fix has one live check (07:20, load 18.6) and the totals vary from run to run; the hop-level change is what shows it. The silent-shortfall change (6bf0705d9) has tests, a green gate and one live run (private build, load 44.8) that did NOT exercise the new path: no hop got an empty references answer, so the warning for it is shown only by the tests; its false-warning risk for servers that ignore includeDeclaration is NOT measured. NOT shown: whether a loaded server gives the seed lsp_root_for a call hierarchy item (it was asked once, 0.36 s after the server started, and answered []); the cold cost of the hops named call (20 to 35 s in call 1, 30 s incomingCalls timeouts in call 2 under load) is a language-server wait, not examined.'
---

# BUG: call_graph asks the language server for a caller at the start of its declaration, not at its name, so the hop finds nothing and the result is short with no warning

## Summary

When `call_graph` walks past depth 1, it places each caller with `identity::next`, which returns the tree-sitter declaration start (`pub(super) async fn …`, col 0). `next_node` used that as the position it asks the language server about. rust-analyzer gave no call hierarchy item at that position for 3 of 8 callers. Those hops fell back to `references`, which answered `null` every time, so each waited 5 s on every call (40 s on a cold server) and returned 0 edges. The result had no warning, and it held 9 depth-1 edges where the main checkout gave 53 edges to depth 3.

## Class fit

The trait shown is a plausible short answer: the tool returns a graph with no warning although whole levels of it were not resolved. No existing class names a position handed to the language server at the wrong column, so this uses the escape hatch; the nearest classes are false zeros, which this bug differs from because the zero comes from one wrong argument, not from a missing wait.

## Symptom (Effect)

On a fresh linked worktree (`lsp_root_for`, `callers`, 7 calls), the live check of 2026-11-20 gave 9 edges in 6 files, all depth 1, in every call from 2 to 7. None of the calls 2 to 7 starts with a warning. Call 2 took 40.7 s, call 3 24.9 s and calls 4 to 7 5.5 s each. The same call on the main checkout (warm server, `detail_level=full`) gave 53 edges across 12 files, all `lsp`, depth 3.

## Reproduction

1. Make a fresh worktree and run the probe of bug `7bb565987d2f25c7` with `RUST_LOG='info,codescout::lsp=debug,codescout::tools=debug'` on a binary that contains commit `3924d249a` (the per-hop debug lines).
2. In the server log, grep `call_graph hop resolved` and `prepareCallHierarchy gave no item`.

Script of the run: `run_cg_hoplog_20261120.sh` in the session scratchpad; the server log was `call-graph-hoplog-20261120.server.log` (3828 lines, not kept).

## Environment

Linux, rust-analyzer behind the codescout mux, `target/release/codescout` built 2026-11-20 06:23 (after `3924d249a`), machine load 10.9 at the start.

## Root cause

Read from the code, with the log as evidence:

- `identity::next` (`src/tools/symbol/call_graph/identity.rs`): for a caller whose edge has no `target` (tree-sitter edges, and LSP edges whose hierarchy item has an empty range) it reads the edge's file with tree-sitter and returns `position(found)`, the `start_line` and `start_col` of the declaration node.
- `CachedResolver::next_node` made that the node's `definition`, the position `one_hop_at` asks the server about. The comment on `TraversalNode.definition` says it is "the provider's query position; do not replace it with an AST range start". The identity key is a separate value (`canonical`), and it is meant to be the declaration start.
- The log shows the position: `list_overview` line=201 col=0, and 0-indexed line 201 of `list_overview.rs` is `pub(super) async fn list_overview(`; `do_rename` line=826 col=4 is `    async fn do_rename(`. The seed `lsp_root_for` is at col 7, its name, because the seed comes from `documentSymbol`.
- At those positions `prepareCallHierarchy` answered `[]` for `list_overview`, `get_lsp_client` and `resolve_range_via_document_symbols`, so `resolve_via_ts` called `references`, which answered `null` (4 bytes) every 200 ms until the 5 s budget, or the 40 s `PROGRESS_CEILING` while a progress token was open.

CORRECTION: an earlier version of this file named `CachedResolver::lookup_pos` and `LspClient::workspace_symbols` as the cause. That was read from the code and was wrong for this walk: `lookup_pos` serves the seed (the `positions` map) and a fallback in `one_hop_at`, and a first fix there left the new test red. Callers come through `identity::next`.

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

Committed in `4315a8de5` (`experiments`), 2026-11-20. `identity::query_position(name, definition)` finds the whole-word name in the declaration's first four lines (the last segment of a path name such as `Type::method`) and returns its position, or `definition` unchanged when it is not found. `next_node` gives the `TraversalNode` that position as the query position, and keeps `canonical(...)`, the declaration start, as its identity key, so what counts as the same declaration does not change.

Limits, not tried: a name that also appears earlier in the declaration (`pub(in crate::foo) fn foo`) is found at the earlier place, and the hop then behaves as before; columns are bytes, so a non-ASCII line before the name is not handled; the resolution cache keys on the query position, so rows cached for these hops under the old position are not hit once.

Second change, the silent shortfall, committed in `6bf0705d9` (`experiments`), 2026-11-20: in `resolve_via_ts` (callers) an empty `references` answer is now a `RecoverableError` ("the language server gave no `references` for `x`, not even its declaration", with a hint that an empty caller list here does not show that nothing calls it). The walk reports it in the result's warning, and an empty adjacency is never cached. The basis: `LspClient::references` asks with `includeDeclaration: true`, so a server that resolved the symbol returns at least the declaration, and `LspClient::references` keeps the empty answer on a wait that ran out (its comment says so). Alternative not taken: a new return type through `LspClientOps::references` that tells a wait that ran out from an empty answer; it touches the trait, the mock and three implementations. Risk, NOT measured: a server that ignores `includeDeclaration` answers `[]` for a symbol with no callers, and call_graph would now warn for it.

## Fix provenance

- **SHA:** `4315a8de5` (`experiments`)
- **patch-id:** `00477b40dab7`
- **SHA:** `6bf0705d9` (`experiments`)
- **patch-id:** `e4fcccfb228a`

The first pair is the caller position, the second the silent shortfall. The per-hop debug lines (`3924d249a`) are a diagnostic and not part of the fix.

## Tests added

- `tools::symbol::call_graph::tests::a_caller_placed_by_workspace_symbol_is_asked_about_at_its_name` (`mod.rs`): `seed` is called by `caller`, called by `upper`; the mock gives a call hierarchy item only at the name column. Red on the old code (the walk returns `caller → seed` and never finds `upper`), green with the fix, and red again with the fix unwired. The name says `workspace_symbol` from the first version of this test; the position comes from `identity::next`.
- Five unit tests of `query_position` in `identity_tests.rs`: a keyword-led declaration, an indented method, an attribute line before the declaration, a longer identifier or a missing name leaves the position, a path name. Not seen red first (the function did not exist).
- For the second change (`6bf0705d9`): `resolve_one_hop_ts_fallback_callers_without_any_references_is_an_error` and `identity_tests::a_hop_the_server_gave_no_references_for_is_named_in_the_warning` (both red on the old code: `Ok([])`, and `callers: []` with no warning; green after), and the guard `resolve_one_hop_ts_fallback_callers_with_only_the_declaration_is_a_zero` (a declaration-only answer stays a zero; green before and after). Gate of 2026-11-20 on it: format, clippy, lean (11857) and default (11955) lanes and Python (1976) green.
- Gate of 2026-11-20 on the first change: Python 1976 passed, clippy (both feature sets) and the lean and default lanes green (11952 passed in the default lane).

## Workarounds

Ask `call_graph` with a seed that is the symbol of interest, or use `references` on each caller.

## Resume

Live check, 2026-11-20 07:17, on the binary built 07:16:51 (after `4315a8de5`), fresh worktree, the probe of bug `7bb565987d2f25c7` with the per-hop debug lines (script `run_cg_poscheck_20261120.sh`, server log `call-graph-poscheck-20261120.server.log`, scratchpad, not kept). Before = the same probe at 06:28 on the binary without the fix.

| | before | after |
|---|---|---|
| `list_overview` hop | 201:0, no item, waits, `0 edge(s)` | 201:20, 163 ms, `ok, 1 edge(s)` |
| `get_lsp_client` hop | 500:0, no item, waits, `0 edge(s)` | 500:20, 973 ms, `ok, 12 edge(s)` |
| `resolve_range_via_document_symbols` hop | 609:0, no item, waits, `0 edge(s)` | 609:13, 305 ms, `ok, 3 edge(s)` |
| hops with no hierarchy item, calls 2 to 7 | 3 per call | 0 |
| calls 4 to 7 | 5.5 s each | 0.6 to 0.7 s each |
| call 2 | 40.7 s | 18.0 s |
| result of calls 2 to 7 | 9 edges in 6 files, no warning | 29 edges in 10 files |
| call 1 | 55.0 s, warning for 3 hops | 55.1 s, warning for 1 hop (`call`) |

The three hops now ask at the name column, the server gives each a hierarchy item, and the warm calls have 5 hops that each finish in under 10 ms. Caution on the totals: a run of 2026-11-19 09:43 (run 3 of bug `7bb565987d2f25c7`, before any fix) also gave 29 edges and 0.5 s for calls 3 to 7, so the totals alone do not show the fix; the per-hop positions and the hop with no item do.

What the run still shows: the seed `lsp_root_for` (1204:7, its name) was asked for a call hierarchy item once, 0.36 s after the server finished initialising (05:17:56.72 initialised, 05:17:57.07 asked), and the answer was `[]`; its `references` fallback then took 18.6 s. The seed is never asked again in calls 2 to 7, because its 9 edges are cached after call 1. So `[]` is shown only for a server in its first fraction of a second; whether a loaded server gives the seed an item is NOT shown. In call 1 the three hops named `call` (`symbols.rs:205:13`, `call_graph/mod.rs:736:13`, `edit_code.rs:245:13`, each at the name) waited 34.6 s and ended at the budget with the warning; in call 2 they took 17.3 s and returned 123, 110 and 31 edges. That is a cold server working, not a position problem, and the warning says so.

Open: whether a `[]` from `prepareCallHierarchy` in the cold window should be asked again, as `references` and `documentSymbol` are, before the hop falls back to tree-sitter (the seed's `[]` came 0.36 s after start); whether a hop with no item should wait on `null` `references` at all; the silent shortfall is fixed in `6bf0705d9`. Live run 2026-11-20 07:50 on a PRIVATE release build of `HEAD` `8c7614f3f` (default features, not `cargo rb`; machine load 44.8 at the start): no regression (calls 4 to 7 took 0.7 to 1.3 s, 29 edges in 10 files, no hop with the new `not even its declaration` error), but the new path was NOT exercised: no hop got an empty `references` answer in that run, so the warning for it is shown only by the tests. The warnings of calls 1 and 2 named the three `call` hops that ran out of the call's time (call 1, 55.1 s) or hit the client's 30 s `callHierarchy/incomingCalls` timeout (call 2, 30.8 s): existing paths. The depth-1 edges stay labelled `ts` in calls 3 to 7: the tree-sitter edges of the cold first call are served from the cache afterwards (same 29 edges; the label differs from the `lsp` label of a warm server).

## References

- Bug `7bb565987d2f25c7` (the call-level time bound, fixed in `4bd546161`); the per-hop debug lines are `3924d249a`.
- `src/tools/symbol/call_graph/mod.rs` `CachedResolver::lookup_pos`, `src/lsp/client.rs` `LspClient::workspace_symbols`, `src/tools/symbol/call_edges/resolver.rs` `resolve_via_ts`.
