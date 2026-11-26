---
kind: entry
status: open
title: 'Codex threads re-send the bootstrap guide repeatedly in one thread: 10 rekey and 8 activate re-sends in 48 h, 4 to 6 per thread'
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
severity: low
status_since: 2026-11-26
unverified: true
---

**Observed:** `.codescout/usage.db`, engine `session-opener`, last 48 h (2026-11-24 to 2026-11-26), rows with `rearm` = `rekey` (10 rows, 16.6 KB) or `activate` (8 rows, 14.6 KB). Several repeat inside ONE session id on ONE server: `01a216ec` had 6 rekeys on server `f3626f99` (19:17, 19:27, 19:33, 20:58 and more), `01a21546` had 4 on `a43faa31` and `cc3fee54`, `01a21972` had 2 activates and 1 rekey. These ids match live Codex thread ids in `list_sessions` (`codex:/home/marius/.codex:01a216ec-...`, `01a21546-...`, `01a21972-...`). Sessions `72b5fd28` and `01a213fe` (3 more activate rows) were not matched.

**Mechanism (read at the call site only):** `poll_rendezvous` (`src/server.rs` ~1505) calls `led.rekey(&session)` whenever `Rendezvous::poll()` reports a changed id; the `activate` cause is the blunt `led.clear(Activate)` when no companion rendezvous is active (`src/tools/config/mod.rs` ~341), which fires on every activation including a return to the home root. I did not read `Rendezvous::poll` or any Codex hook.

**Unverified:** that the Codex harness is the cause, and whether each repeat is a new conversation (a legitimate opener) or the same one.

**Cost:** about 31 KB in 48 h on this machine, against 92 KB for the project_switch cause, which is fixed (4fa2382ef).
