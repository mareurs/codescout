# kotlin-lsp memory runaway: what holds and what to reuse

Full record: `docs/issues/archive/2026-06-19-kotlin-lsp-uncapped-jvm-heap.md` (status `fixed`; its "Live capture 2026-07-08" section holds the evidence).

- **`-Xmx2g` does not bound native memory.** Native memory alone reached 35.6 GB and 37.4 GB on 2 of 3 captures (2026-07-08). The flag is in the kotlin default config (`src/lsp/servers/mod.rs`, test `kotlin_caps_jvm_heap`).
- **The real defence is `watch_memory`** (`src/lsp/mux/process.rs`). It kills the LSP process group when rss+swap passes `CODESCOUT_LSP_KILL_RSS_CEIL_MB` (default 24 GiB), or when host `MemAvailable` is low while the process is at least 8 GiB. `CODESCOUT_LSP_MEM_KILL_DISABLE=1` turns it off. Verified in the code 2026-11-27.
- **Known limit:** a memory kill is a mid-life kill and does not count toward the LSP circuit breaker, so a slow kill, respawn, grow loop is possible. The doc proposes a per-workspace backoff. Not checked whether it landed.
- **Where the rogue process came from:** codescout's own small Kotlin fixture, not the `backend-kotlin` project. Its instances stayed under 500 MB.

Reusable monitoring pattern:
- Poll with exact-name `pgrep -x kotlin-lsp`. `pgrep -f` matches the monitor's own script text.
- Do not grep logs for `oom` case-insensitively: it matches `Room` and `Classroom` in this codebase.
