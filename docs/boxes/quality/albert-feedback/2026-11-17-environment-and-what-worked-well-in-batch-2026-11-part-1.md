---
kind: entry
status: open
title: Environment and what worked well in batch 2026-11 part 1
build: afac1bb72
created: 2026-11-17
entry_kind: note
status_since: 2026-11-17
---

Source: Albert's batch `albert-feedback-2026-11-part1`, file `environment.md`, reported 2026-11-16. It describes the setup behind every finding of the batch.

- **OS:** Linux 7.0 (x86_64), 16 logical CPUs, 30 GiB RAM.
- **Client:** Claude Code 2.1.325. Model: Claude Opus 5.5.
- **codescout:** `codescout version` returned `{"version":"0.15.0","git_sha":"afac1bb72","git_dirty":false}`. Built with `cargo build --release` (default features: `remote-embed`, `http`; sqlite-vec, no Qdrant) into a separate target directory, so the daily build stays in place.
- **MCP launch:** a wrapper script sets the embedder environment and execs the experimental binary with `start`. It is registered with `claude mcp add --scope local` in the two test projects only. Every other project keeps the daily build (user scope).
- **Catalog:** `LIBRARIAN_DB` points at a private copy of the machine-wide `catalog.db` (taken with `sqlite3 .backup` before the first run), so the daily catalog is not written. The per-project `.codescout/` (embeddings, usage, memories) is shared with the daily build; it was backed up first.
- **Companion plugin:** codescout-companion 1.22.0 from the marketplace, git `2ddebb34cb9440496c46003d7093bfac5ca7531f`. Its hooks resolve the binary through `PATH` first, so **hooks run the daily build, not the experimental one**. Only the MCP server is experimental. `hot-view` and other new CLI commands are therefore not exercised by hooks.
- **session-bridge:** 0.2.2, same marketplace commit.
- **Embedder:** remote OpenAI-compatible HTTP on localhost, model `nomic-ai/CodeRankEmbed`, 768 dimensions; reranker and sparse vectors off.
- **Projects under test:** a private project of about 22,000 tracked files (mostly media, research material and scripts), and the codescout repository itself, about 6,600 tracked files (Rust, Python, markdown).

**Worked well (from the batch index):**

- The release build of `afac1bb72` was clean and quick (4m17s). `codescout version` reports the exact SHA and `git_dirty: false`, which proved which build was running.
- `workspace(status)` names the server's `git_sha`, pid and build id, so "which binary does this session use?" took one call after the reconnect.
- `index(status)` shows `written_by` against `reading_binary_sha` and `behind_commits`, which made it clear the index came from an older build and was 662 commits behind.
- The `LIBRARIAN_DB` override let the experimental build run on a copy of the shared catalog while the daily build kept using the original.
