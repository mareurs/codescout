# Environment

- **OS:** Linux 7.0 (x86_64), 16 logical CPUs, 30 GiB RAM.
- **Client:** Claude Code 2.1.325. Model: Claude Opus 5.5.
- **codescout:** `codescout version` → `{"version":"0.15.0","git_sha":"afac1bb72","git_dirty":false}`.
  Built with `cargo build --release` (default features: `remote-embed`, `http`; sqlite-vec,
  no Qdrant) into a separate target directory, so the daily build stays in place.
- **MCP launch:** a wrapper script that sets the embedder environment and execs the
  experimental binary with `start`. Registered with `claude mcp add --scope local` in the two
  test projects only; every other project keeps the daily build (user scope).
- **Catalog:** `LIBRARIAN_DB` points at a private copy of the machine-wide `catalog.db`
  (taken with `sqlite3 .backup` before the first run), so the daily catalog is not written.
  Per-project `.codescout/` (embeddings, usage, memories) is shared with the daily build;
  it was backed up first.
- **Companion plugin:** codescout-companion 1.22.0 from the marketplace, git
  `2ddebb34cb9440496c46003d7093bfac5ca7531f`. Its hooks resolve the binary through `PATH`
  first, so **hooks run the daily build, not the experimental one** (only the MCP server is
  experimental). `hot-view` and other new CLI commands are therefore not exercised by hooks.
- **session-bridge:** 0.2.2, same marketplace commit.
- **Embedder:** remote OpenAI-compatible HTTP on localhost, model `nomic-ai/CodeRankEmbed`,
  768 dimensions; reranker and sparse vectors off.
- **Projects under test:**
  - a private project, ~22,000 tracked files, mostly media/research material and scripts;
  - the codescout repository itself, ~6,600 tracked files (Rust, Python, markdown).
