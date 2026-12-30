---
kind: entry
status: open
title: 'Laptop: one rust-analyzer per worktree takes 3 to 5 GB; five at once fill the 27 GB swap'
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
status_since: 2026-12-30
---

**What:** on 2026-12-30 14:25 the link `~/.cargo/bin/rust-analyzer -> /usr/bin/rustup` was made again on the 54 GiB laptop. It was lost in the move, so 38 of 46 running codescout servers could not start a Rust language server. `references` on a Rust file works again (9 hits for `dense_only`, checked).

**Side effect, measured 14:32:** within 7 minutes five `rust-analyzer` processes ran, one per checkout: 13.5 GB resident and 9.8 GB in swap. Swap (zram, 27.3 GB) went from 20 GB used to full at its peak, then 24 GB. 15 to 19 GB of memory stayed available, and the journal showed no `earlyoom` kill. The load average reached 188 while builds of other sessions ran too, so not all of it is from this.

**Why it matters:** `earlyoom` prefers `rustc`, `cargo` and `rust-analyzer`, so a gate can be the one that is killed.

**Look at again:** when `earlyoom` kills something on the laptop, or a gate ends without a cause. Then limit the number of language servers at once, or remove the link.

**Undo:** `rm ~/.cargo/bin/rust-analyzer`.
