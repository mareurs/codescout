---
kind: entry
status: landed
title: 'Codex threads re-send the bootstrap guide repeatedly in one thread: 10 rekey and 8 activate re-sends in 48 h, 4 to 6 per thread'
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-26 open -> landed codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
severity: low
status_since: 2026-11-26
unverified: true
---

**Observed:** `.codescout/usage.db`, engine `session-opener`, last 48 h (2026-11-24 to 2026-11-26), rows with `rearm` = `rekey` (10 rows, 16.6 KB) or `activate` (8 rows, 14.6 KB). Several repeat inside ONE session id on ONE server: `01a216ec` had 6 rekeys on server `f3626f99` (19:17, 19:27, 19:33, 20:58 and more), `01a21546` had 4 on `a43faa31` and `cc3fee54`, `01a21972` had 2 activates and 1 rekey. These ids match live Codex thread ids in `list_sessions` (`codex:/home/marius/.codex:01a216ec-...`, `01a21546-...`, `01a21972-...`). Sessions `72b5fd28` and `01a213fe` (3 more activate rows) were not matched.

**Mechanism (read at the call site only):** `poll_rendezvous` (`src/server.rs` ~1505) calls `led.rekey(&session)` whenever `Rendezvous::poll()` reports a changed id; the `activate` cause is the blunt `led.clear(Activate)` when no companion rendezvous is active (`src/tools/config/mod.rs` ~341), which fires on every activation including a return to the home root. I did not read `Rendezvous::poll` or any Codex hook.

**Cause (verified 2026-11-26 at the bytes):** the companion hook stamps every server slot whose `ppid` is in its own ancestry (`codescout-companion/hooks/session-start.mjs:74`, `lib.mjs` `refreshLivenessStamp` and `ownAncestry`). The ancestry walk ends at the nearest Codex process. Under the Codex app-server one `codex` process (pid 165271) is the parent of EVERY thread server, in every project. At 21:52:33 all 15 live Codex slots in `~/.local/state/codescout/servers/` had `ppid` 165271 and the same `session` 01a219c6-6bea-..., `hook_source` resume, `hook_at` 21:52:33, in cwds as different as codescout, claude-plugins, MRV-poc, mirela/backend-kotlin and transcriber. So a SessionStart in one thread stamps its id into all of them, and each server's `poll()` sees a changed session and calls `rekey`: the ledger is re-pointed at another thread's conversation and the opener re-sent. Each server's telemetry id stays its own, which is why one cc_session_id shows several rekeys.\n\n**Fix landed (claude-plugins a409dfe, local, not pushed):** `isSlotOfAnotherCodexThread` in `codescout-companion/hooks/lib.mjs`; the SessionStart scan skips a slot whose session is another thread's under a Codex host. Test: `session-start.test.sh`, "rendezvous (codex threads)", red before (sibling slot overwritten), green after; 109 `.mjs` tests and the liveness suite pass. **Not verified live:** a real Codex app-server after the plugin reload; the rekey rows in `usage.db` should stop. **Left open:** `refreshLivenessStamp` still refreshes `hook_at` of sibling slots under the same codex parent (it has no session id); it keeps a sibling's gate open but changes no session.\n\n**Not verified:** the effect on attribution of other server-side state keyed by the rendezvous session; and the fix. Candidate: for a Codex host, stamp only a slot whose `session` already equals the hook's session (or is empty); the `ppid` match cannot tell threads apart.

**Cost:** about 31 KB in 48 h on this machine, against 92 KB for the project_switch cause, which is fixed (4fa2382ef).
