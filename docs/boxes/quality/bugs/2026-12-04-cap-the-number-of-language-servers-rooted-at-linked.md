---
kind: entry
status: fixed
title: cap the number of language servers rooted at linked worktrees
closed: 2026-12-30
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
- '2026-12-29 open -> wontfix codescout:11524cc6-514a-433f-9da3-1e332885a596'
- '2026-12-30 wontfix -> open codescout:277c7017-e194-4264-aba3-01acaa359b8c'
- '2026-12-30 open -> fixed codescout:277c7017-e194-4264-aba3-01acaa359b8c'
severity: low
status_since: 2026-12-30
---

## Summary
The LSP pool allows 10 clients, and a rust-analyzer rooted at a linked worktree takes up to 5 GB RSS plus a fresh `target/` and a `cargo check` child. Several worktrees at once fill memory (seen: five servers of 3.7 to 5.7 GB, swap full).

## Open
Feature request. Not measured: the CPU, memory and target/ cost of the server and its check child after the first answer. Decide a cap, and what to evict (the least recently used worktree server).

Read in the code 2026-12-18 (HEAD 7637856d0): a global cap exists. `LspManager` starts with `max_clients: 10` (`src/lsp/manager.rs:925`), `evict_lru_if_at_capacity` evicts when the pool is at the cap, and it picks by (restart-cost tier, last use), so Kotlin and Java servers go last; idle clients are also reaped after `idle_ttl`. What the entry asks for is narrower: a cap for servers rooted at linked worktrees only, with the least recently used worktree server evicted first. That does not exist. A snapshot of 2026-12-18 shows 14 `rust-analyzer` processes, the largest 1.2 GB; this is one reading and not the 3.7 to 5.7 GB of the sighting, so the cost is still not measured. The cap value is the operator's decision.

Origin: [[2026-11-22-the-language-server-a-linked-worktree-gets-answers-its-first]]

## Closed

Reopened on its own condition and fixed on 2026-12-30, at the operator's request: language servers filled the memory of the 54 GiB laptop, and `earlyoom` stopped three `rustc` that day.

**The cap:** one `rust-analyzer` per 16 GiB of RAM, at least two, over the whole machine and not only for linked worktrees (`src/lsp/mux/cap.rs`). Each mux looks at the cap every 10 s and ends itself when it is surplus and unused for 2 minutes, the longest unused first. The pre-warm does not start a server at the cap. `CODESCOUT_LSP_MAX_RUST_SERVERS` replaces the number.

**Measured, this repository, laptop, 2026-12-30:**
- Memory (RSS and swap, two runs): 4.5 GiB after the load, 7.4 and 7.7 GiB after 30 `references`. First answer 10 and 11 s after the start.
- With `cachePriming` off (one run): 2.8 GiB after the load, 6.0 GiB after 30 `references`, first answer after 17.8 s. Not adopted.
- Replay of 10,174 recorded calls that can start a Rust server, against no cap (583 starts): cap 2 gave 114 more starts, cap 3 gave 30, cap 4 gave 5, cap 6 gave 0. Model: a server lives 33 minutes after its last call; session ends are not modelled.
- By that model 6, 4 and 4 servers lived at the three stops of `earlyoom`.

**Not known:** the same numbers for other projects and machines. Languages other than Rust have no cap. What stays open: [[2026-12-30-the-cap-on-rust-analyzer-servers-what-is-not-covered]].

## Fix provenance

- **SHA:** `a5fb4df754bf8e70450acf9de93767bae66471e1` (`experiments`)
- **patch-id:** `09707db785464884d3bed3e1049903b0a01701f6`
- **SHA:** `e1f3fd218c89b5d7056436d3c3df60319862208f` (`experiments`)
- **patch-id:** `6c5af16735804d858567a16b95c5469269f51277`
- **SHA:** `0133a2ca75f74a82bf010e15309eb0769f7a8298` (`experiments`)
- **patch-id:** `fa6f32bdb0f4481bcd73fa84d8bf292e312aa794`
