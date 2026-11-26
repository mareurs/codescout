---
kind: entry
status: live
title: How long does a cold rust-analyzer take to answer its first request, and what does it do meanwhile?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- lsp
---

**Measures:** **How long a cold rust-analyzer takes to answer its first request, and what it does meanwhile.** `first-answer` samples one request every 5 s until the first non-empty answer, under three option sets (`ARM=prod\|nocheck\|min`). `first-query` waits T s (or, with `READY=1`, until `Indexing` has ended and no progress token has been active for 15 s), then times the first and the second `textDocument/references` and prints each progress token's end. `rename` polls `textDocument/rename` every 0.5 s and prints each change of the answer. `mcp-call` drives `codescout start` over stdio in a given directory, with an optional delay before the first call, so the pre-warm can be seen from outside

**Run:** `POS_LINE=<n> POS_COL=<n> codescout py <attached probe-ra-first-query.py> ROOT FILE T`; the other three take `--help`. Run each in a fresh `git worktree add --detach` whose `target/` you delete before the run; stop it with `scripts/worktree-remove.sh --stop`

**Know before you run it:** **Each run starts a server of up to 5 GB; start one only when `MemAvailable` is above about 9 GB.** On 2026-11-18 `earlyoom` killed 5 to 7 GB compiles at 5% available, in several sessions at once. **Load changes every number and the scripts do not record it**: the same arm took 17.3 s and 32.2 s in two rounds at load 40 and 65 (bug `83450f3ddefa7387`); read `/proc/loadavg` beside each run and repeat each arm. **`documentSymbol` after `didOpen` answers in 0.2 s whatever the options**: it is served from a single-file parse and says nothing about the workspace load; use `references`. rust-analyzer answers a request sent during the load with a fast empty result or error (`-32602`) or holds it until the load ends; a `null` is not a failure of the probe. **A server killed with SIGKILL leaves its `cargo check` child running**, and the next run in the same worktree then shares its load. A cold `target/` adds a 33 to 38 s compile-time-deps phase that the main checkout does not pay. One file and one symbol per run: the first query on a second symbol is not measured. Measured 2026-11-18 on a fresh worktree: `Indexing` ended at 52 to 62 s, `cargo check` ran about 109 s more, and a first `references` on an idle server took 4.48 s (one run at load 42)
