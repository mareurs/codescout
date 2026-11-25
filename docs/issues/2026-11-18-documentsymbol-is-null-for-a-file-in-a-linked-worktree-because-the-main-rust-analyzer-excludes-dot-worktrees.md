---
id: e0e36385bef18e11
kind: bug
status: fixed
title: 'BUG: a file in a linked worktree under .worktrees gets null from documentSymbol while the main project is active, because the main rust-analyzer excludes .worktrees and no client is rooted in the worktree'
owners:
- marius
tags:
- cluster/unclassified
- lsp
- worktree
closed: 2026-11-18
opened: 2026-11-18
severity: medium
unverified: The glob overview and other glob shapes were not routed or checked. The real-repository checks ran on two worktrees, once each, with the binary's build time as the only evidence that it holds the fix (the version string, 0.15.0, does not name a commit). edit_code and call_graph go through get_lsp_client like references but were not run on a worktree file. Not pushed.
---

# BUG: a file in a linked worktree under .worktrees gets null from documentSymbol while the main project is active, because the main rust-analyzer excludes .worktrees and no client is rooted in the worktree

## Summary

With the main checkout as the active project, `symbols(name=…, path=".worktrees/<wt>/src/…rs")` answers "0 matches" and a warning: "the language server answered textDocument/documentSymbol with null … on every attempt for 5040 ms". The null never ends. The same file in the main checkout answers at once. A rust-analyzer rooted in the worktree answers in 5.2 s. Seen by the session `codescout-d0` (9 nulls in a row, also after `/mcp`) and reproduced here 1 of 1.

## Class fit

No class in the part of the roster that was readable describes this defect, so the tag is the sanctioned escape hatch. The nearest class is a value that is right in one frame and named for another: the exclusion of `.worktrees` is right for the main root, but the call routing sends a worktree file to that root's server anyway. Whether that fits the class was not decided, because the roster was read only to line 500 of 936.

## Symptom (Effect)

From the transcript of `codescout-d0` (session `34e22b84`), 2026-11-18 08:14 to 08:17 UTC:

```
the language server answered textDocument/documentSymbol with null for /home/marius/work/claude/codescout/.worktrees/albert-fixes-20261118/src/tools/config/mod.rs on every attempt for 5035 ms
```

Same file in the main checkout: `format_project_status` found at `L1507-1532`. In the same session `symbols(path=…/activation_index.rs)` in the worktree answered from tree-sitter with `[lsp warming]`.

The hint in that error says "Retry shortly". For this cause no retry ever succeeds, so the hint misleads.

## Reproduction

Repro 1 of 1 in the product, on a server with the main project active:

```
symbols(name="format_project_status", path=".worktrees/albert-fixes-20261118/src/tools/config/mod.rs")
-> 0 matches + documentSymbol null warning (1009 ms)
symbols(name="format_project_status", path="src/tools/config/mod.rs")
-> found, L1507-1532
```

Standalone probe (a stdio client that starts `rust-analyzer 1.99.1` and asks `documentSymbol` every 5 s; cargo check, build scripts and proc-macros off in every run; the only variables are the root and `files.excludeDirs`). File: the worktree's `src/tools/config/mod.rs`.

| Run | Root | excludeDirs | didOpen | Result |
|---|---|---|---|---|
| A | worktree | none | no | 58 symbols at 5.2 s |
| D | main | none | no | 58 symbols at 36.6 s, RSS 4.5 GB |
| B | main | `[".worktrees"]` | no | never in 100 s; after load: `file not found` |
| B′ | main | `[".worktrees"]` | yes | never in 70 s; `null` after load ended (13.6 s and 41.1 s) |

B and D differ only in the exclusion. B′ gives the same `null` that the product reports (codescout sends `didOpen` before `documentSymbol`, `src/lsp/client.rs:1567`). The `notify-rs inoti` thread used 6.4 s of CPU in B′ and then stayed idle.

## Environment

Linux, Claude Code, rust-analyzer from toolchain `1.99.1`, repo with 30 linked worktrees under `.worktrees` and 30 directory symlinks there. Swap was full during the probes (49 151 of 49 151 MB), RAM available about 27 GB.

## Root cause

Established in the probe: with `files.excludeDirs: [".worktrees"]` a rust-analyzer rooted at the main checkout does not know files under `.worktrees`, and answers `null` for an opened one. `initialization_options` (`src/lsp/init_options.rs:72`) sends that exclusion on purpose; the archived bug `2026-10-23-documentsymbol-null-window-…` made it.

Read in the code: `search_files_restricted` (`src/tools/symbol/symbols.rs:520`) joins the path to `root` and calls `get_or_start(lang, root, …)` (line 596). It never asks whether the file lies inside a linked worktree. `LspManager::get_or_start` keys clients by `(language, workspace_root)`.

Not established: that the product's call used the main root. This follows from the path in the error and from that code. The caller that supplies `root` was not read. The binary age of the running main rust-analyzer was not checked against `init_options.rs`.

## Evidence

- Transcript of session `34e22b84-c16c-4cfb-ac74-479aa520d9b5` (profile `kat`), lines with `documentSymbol`.
- The probe outputs of runs A, B, B′, D (2026-11-18, about 10:40 to 11:00 local). The script was in the session scratchpad and may be gone.
- `ps` at 10:18: rust-analyzer with `cwd` in `.worktrees/e4b1-refresh-20261117` and `.worktrees/box-command-20261117`, none in `albert-fixes-20261118`.

## Hypotheses tried

- H1, the exclusion hides the file from the main server: supported by B vs D and by B′.
- H2, a watcher that walks the directory symlinks without end (`35bcf086deeb7cbe`): not supported in these runs. The warning text names 31 directory symlinks, and the watcher was idle after load in B and B′. Not measured in the product's own server.

## Fix

Landed on `experiments` as `64105b3e1` on 2026-11-18, by fast-forward from branch `fix/lsp-worktree-routing-20261118`. Gate green on that tree (FMT, CLIPPY, LEAN, DEFAULT, python light). Checked on this repository after the shared binary was rebuilt (`target/release/codescout`, 12:52 on 2026-11-18, after the merge at 12:40): `symbols(name="format_project_status", path=".worktrees/box-command-20261117/src/tools/config/mod.rs")` with the main project active found the symbol and gave no null warning. After a reconnect, with the same binary (build time unchanged), `symbols` on `.worktrees/entry-log-20261117/src/tools/config/mod.rs` found it too, and `references(symbol="format_project_status", path=".worktrees/box-command-20261117/src/tools/config/mod.rs")`, which goes through `get_lsp_client`, returned 4 references in 2 files of that worktree. Not pushed.

`util::path_security::lsp_root_for_path` (pure) and `lsp_root_for` (reads `list_git_worktrees`) pick the deepest linked worktree inside the project root that contains the file, else the project root. They are used by `get_lsp_client` (references, symbol_at, call_graph, edit_code), `search_files_restricted` (`symbols` with name and path), `list_overview` (one file, and a directory) and `resolve_range_via_document_symbols`. `timer.record` in the two loops takes the chosen root.

Live check, 2026-11-18: scratch repo with one linked worktree, MCP over stdio, `symbols(name, path)` with the main project active. The installed binary answered `0 matches` and the `gave no symbols` warning (6.2 s and 5.1 s). The binary built from the branch found `beta` in 0.3 s. Controls: `alpha` in the worktree copy gave `0 matches` without the warning; `alpha` in the main copy was found. Observed during the check: the binary built from the branch started a mux with `--cwd <repo>/.worktrees/feat` and a rust-analyzer under it, so a server rooted at the worktree served the calls.

Not routed, on purpose or not yet:

- the glob overview: `resolve_glob_for` matches no file under `.worktrees`, so that branch never sees one (other glob shapes not checked);
- `audit_doc_refs/resolver.rs:697`, which resolves doc references against the repository root;
- the hint text "Retry shortly", still wrong for a file no server knows;
- a mutation-probe slot (`list_git_worktrees` skips it, `.worktrees` is still excluded);
- `failed_start` in `search_files_restricted`, keyed by language only.

## Fix provenance

- **SHA:** `64105b3e1` (`experiments`)
- **patch-id:** `19fe4a32b189`

## Tests added

- `util::path_security::tests`: 7 tests (a file in a worktree, outside every worktree, nested worktrees in either order, a name sharing only a string prefix, a worktree outside the root, the directory read, a probe-pool slot).
- `fs::tests`: 2 tests on `get_lsp_client`.
- `tools::symbol::worktree_routing_tests`: 8 tests (name search, file overview, directory overview, range resolution; each with a guard for a file of the project), on `lsp::mock::RootRecordingProvider`.

Each positive test failed first on `left: [repo] right: [worktree]`. The directory overview was checked by mutation. Gate green on 2026-11-18: FMT, CLIPPY, LEAN, DEFAULT, python light.

## Workarounds

Use `grep` and `symbols` on the path; `symbols(path)` serves a worktree file from tree-sitter. Activating the worktree gives `languages: []` and removes `references`, `call_graph` and `symbol_at` (`40a8ed2b60f03110`). Pinning with `workspace="<worktree path>"` on one call was not tested.

## Resume

1. Decide the leftovers named under Fix (the hint text, probe slots, `audit_doc_refs`, `failed_start`).
2. The cost of the per-worktree server (first call 23 s, 5 GB, a `cargo check` into a fresh `target/`) is bug [[2026-11-22-the-language-server-a-linked-worktree-gets-answers-its-first]].

## References

- `docs/issues/archive/2026-11-17-activating-a-project-with-no-detected-languages-removes-references-call-graph-and-symbol-at.md` (`40a8ed2b60f03110`)
- `docs/issues/archive/2026-10-23-documentsymbol-null-window-outlasts-the-5s-cold-budget-because-rust-analyzer-scans-the-nested-worktrees.md` (`88f38bdfcecead01`)
- `docs/issues/2026-10-31-rust-analyzer-watcher-walks-the-directory-symlinks-in-resident-private-without-end-so-documentsymbol-stays-null.md` (`35bcf086deeb7cbe`)
- `src/lsp/init_options.rs`, `src/lsp/manager.rs`, `src/tools/symbol/symbols.rs`, `src/lsp/client.rs`
