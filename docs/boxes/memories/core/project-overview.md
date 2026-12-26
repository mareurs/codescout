---
kind: entry
status: in-force
title: Project overview
anchors:
- Cargo.toml sha256:e0510ff99b0d15ff975c64570a6c0831cb2df6fcc3f910be2bd96c0729a00858
- src/server.rs#CodeScoutServer/from_parts_with_env sha256:493923e7682ab5fa83757e27218393f3e26e31852c898cd90123ae376d91fd09
- src/cli/call.rs#CALLABLE_TOOLS sha256:6db9d6680b0d2e758efd5e3789932b1dfe023a8192b0a0bb0c0d4405f7468340
- src/cli/call.rs#SERVER_CALLABLE sha256:6102d1065da9e8ec8e1b25bfa5b3b4db56a776e0545716b6e789bbc877535abd
- src/lsp/servers/mod.rs#default_config sha256:a3fb2b93a8925a8fab6457a2e7b1e248d1e1f3da3e41f2b13387f8ea3c8bc099
- src/retrieval/code_store.rs#VectorBackend/resolve sha256:ecacd2d9d811069b28e2c1fb58d755e081fcab2a045750743908936f8cf8b642
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-23 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 in-force confirmed codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
- '2026-12-26 in-force confirmed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
revisit_by: 2027-03-21
status_since: 2026-12-26
---

## Purpose

codescout is a Rust MCP server (v0.15.0) that gives AI coding agents IDE-grade code intelligence.
It exposes tools for: symbol navigation (LSP + tree-sitter), semantic search (embedder-backed; in-process sqlite-vec by default, Qdrant only with `--features server-stack`), and the box: git-tracked markdown entries with a type and a lifecycle
(bugs, decisions, laws, tasks, memories) under `docs/boxes/`, read and written with `codescout box`. The
librarian behind it indexes the markdown into SQLite; `codescout index` and writes keep its vectors in sync.
Repository memories are entries of `docs/boxes/memories/`. The topic store of the `memory` tool
(`.codescout/memories/`) is deprecated here and stays for repositories that have not migrated and for
workspace members ([[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]]).

## Tech Stack

- Language: Rust (edition 2021, cargo workspace)
- MCP transports: stdio + HTTP
- LSP: rust-analyzer, pyright-langserver, typescript-language-server, gopls, jdtls, kotlin-lsp, clangd, OmniSharp, solargraph, vscode-html/css-language-server, bash-language-server (defaults in `src/lsp/servers/mod.rs::default_config`)
- Semantic search: sqlite-vec by default, Qdrant with `--features server-stack` (`VectorBackend::resolve`, `src/retrieval/code_store.rs`); codescout-embed with remote HTTP embeddings by default, local ONNX (fastembed) only with `--features local-embed`
- Artifact registry: SQLite (librarian)
- Primary MCP client: Claude Code; the README also names GitHub Copilot, Cursor and any MCP-capable agent

## Package

- Binary + lib crate: `codescout`
- Version: 0.15.0  (verified against Cargo.toml 2026-12-26)
- Workspace member: codescout (also includes codescout-embed)

## Key MCP Tool Categories

The registry and its count: [[repo-architecture]] § Tool Registry / Count. The `tools/list` of your own session is the authority, and the registered set is only a ceiling. `Availability` filters remove `references` and `symbol_at` when no language server is available (`call_graph` and `index` left the registry on 2026-12-14 and 2026-12-08; `codescout index` runs the second from the shell), `run_command` when the shell is off, and `search_by_description` when no embedding backend is available. `doc` and `librarian` are in no registry: the door `codescout call doc|librarian` runs them, and `codescout call search_by_description` runs that read tool too (`CALLABLE_TOOLS` and `SERVER_CALLABLE` in `src/cli/call.rs`).

## Runtime Requirements

- `~/.cargo/bin/codescout` symlink → `target/release/codescout` (release build only)
- Qdrant (optional, for semantic search)
- LSP servers installed locally (per language)

## Direction from 2026-12-08: shrink the tool surface, keep the box

The user plans to decrease codescout's MCP tool surface and make the harness lighter, slowly, because it is a burden now. The box, the decision lifecycle and the external read contract must survive. The stable part is the box CLI (`codescout box`) and its `--json` read contract that external consumers call (`box decisions --json`, `box timeline --json`). Measurements taken while the surface changes (gate 2 S2, Stage 4b arms) are not verdicts on the target design. Remove one surface at a time, ranked by usage data; no big rewrite.

## Reaffirmed

2026-12-26: Checked against 8b8bec805. Changed: the purpose names the box and the deprecated topic store. Anchors name symbols, not whole files.
