---
kind: entry
status: in-force
title: Project overview
anchors:
- Cargo.toml sha256:e0510ff99b0d15ff975c64570a6c0831cb2df6fcc3f910be2bd96c0729a00858
- src/server.rs sha256:218e856a2002bf18f5317e3016fd4fda26c45ecdd26aa1ff7161255d9a6534aa
- src/librarian/tools/mod.rs sha256:896711ba5105dcdc38ab5e37e24374c290545edac9ce29d10a6597617e7be572
- src/tools/guide.rs sha256:350a23d99c9d3b9a8a17915d52b17b51710b14bbd8053e6b845653ffa2e0c2aa
- src/lib.rs sha256:706183fae65ec7c347262dc8b64a91ad3629910ff7719ab89f47d86a68dd3c44
- src/main.rs sha256:8b9ee8132ff00da9b8927e5cea090dbdaf0c6f1bf157d4f93596ccefffc9e4ac
- src/cli/call.rs sha256:9b7069d8116582e9e8aca3bff09223c753d43d60b739b76a9c12e018c7148035
created: 2026-12-21
entry_kind: memory
log:
- '2026-12-21 in-force created codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-21
status_since: 2026-12-21
---

## Purpose

codescout is a Rust MCP server (v0.15.0) that gives AI coding agents IDE-grade code intelligence.
It exposes tools for: symbol navigation (LSP + tree-sitter), semantic search (embedder-backed; in-process sqlite-vec by default, Qdrant only with `--features server-stack`), persistent per-project memory (markdown on disk), and an
embedded workspace artifact registry ("librarian") that indexes markdown docs into SQLite.

## Tech Stack

- Language: Rust (edition 2021, cargo workspace)
- MCP transports: stdio + HTTP
- LSP: rust-analyzer, pyright-langserver, typescript-language-server, gopls, jdtls, kotlin-lsp, clangd, OmniSharp, solargraph, vscode-html/css-language-server, bash-language-server (defaults in `src/lsp/servers/mod.rs::default_config`)
- Semantic search: sqlite-vec by default, Qdrant with `--features server-stack` (`VectorBackend::resolve`, `src/retrieval/code_store.rs`); codescout-embed with remote HTTP embeddings by default, local ONNX (fastembed) only with `--features local-embed`
- Artifact registry: SQLite (librarian)
- Primary MCP client: Claude Code; the README also names GitHub Copilot, Cursor and any MCP-capable agent

## Package

- Binary + lib crate: `codescout`
- Version: 0.15.0  (verified against Cargo.toml 2026-10-19)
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

2026-12-21: Checked src/main.rs diff (ea381c757, SIGPIPE default for print-and-exit subcommands); no claim in project-overview changed. Updated architecture topic pointer to [[repo-architecture]].
