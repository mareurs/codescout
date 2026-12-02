# codescout — Project Overview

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

The registry and its count: memory `architecture` § Tool Registry / Count. The `tools/list` of your own session is the authority, and the registered set is only a ceiling. `Availability` filters remove `call_graph`, `references` and `symbol_at` when no language server is available, `run_command` when the shell is off, and `search_by_description` and `index` when no embedding backend is available. `[librarian] doc_over_mcp = false` (this project) removes `doc` and `librarian`.

## Runtime Requirements

- `~/.cargo/bin/codescout` symlink → `target/release/codescout` (release build only)
- Qdrant (optional, for semantic search)
- LSP servers installed locally (per language)
