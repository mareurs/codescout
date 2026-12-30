---
kind: entry
status: done
title: 'Laptop: one rust-analyzer per worktree takes 3 to 5 GB; five at once fill the 27 GB swap'
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:277c7017-e194-4264-aba3-01acaa359b8c'
- '2026-12-30 open -> done codescout:277c7017-e194-4264-aba3-01acaa359b8c'
status_since: 2026-12-30
---

**What:** on 2026-12-30 14:25 the link `~/.cargo/bin/rust-analyzer -> /usr/bin/rustup` was made again on the 54 GiB laptop. It was lost in the move, so 38 of 46 running codescout servers could not start a Rust language server. `references` on a Rust file works again (9 hits for `dense_only`, checked).

**Side effect, measured 14:32:** within 7 minutes five `rust-analyzer` processes ran, one per checkout: 13.5 GB resident and 9.8 GB in swap. Swap (zram, 27.3 GB) went from 20 GB used to full at its peak, then 24 GB. 15 to 19 GB of memory stayed available, and the journal showed no `earlyoom` kill. The load average reached 188 while builds of other sessions ran too, so not all of it is from this.

**Why it matters:** `earlyoom` prefers `rustc`, `cargo` and `rust-analyzer`, so a gate can be the one that is killed.

**Look at again:** when `earlyoom` kills something on the laptop, or a gate ends without a cause. Then limit the number of language servers at once, or remove the link.

**Undo:** `rm ~/.cargo/bin/rust-analyzer`.

**Update 16:30, the "look at again" condition was met on the same day:** `earlyoom` sent SIGTERM to a `rustc` three times after the link was made: 14:50:06 (10.7 GB resident), 15:08:02 (10.0 GB) and 15:13:47 (8.5 GB). The journal of that day shows none before 14:50. No `rust-analyzer` was killed. Free swap fell from 16.3 GB at 14:25 to 0.1 GB at 14:35 and stayed under 0.2 GB in the samples until 15:12. The language servers and large builds of other sessions ran in that time, so the share of each is not known; which gates lost their `rustc` was not checked.

**The servers do end:** at 16:25 two ran, both started at 16:16. One had no client left, and its worktree was already deleted. At 16:28 both had ended, with no command from anyone. How the first five ended was not seen (the codescout servers changed to a new binary at 15:24).

## Closed

The machine has a cap on `rust-analyzer` servers now: 3 on this laptop. [[2026-12-04-cap-the-number-of-language-servers-rooted-at-linked]]. It works when the installed binary holds `0133a2ca7`.
