---
kind: entry
status: fixed
title: 'Codex threads re-send the bootstrap guide repeatedly in one thread: 10 rekey and 8 activate re-sends in 48 h, 4 to 6 per thread'
closed: 2026-12-26
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-26 open -> landed codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-12-26 edited:unverified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-26 landed -> fixed codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-26
unverified: 'CLEARED 2026-12-26: a live Codex thread activated its home root three times on build 9a374b623 and got the opener once'
---

**Observed:** `.codescout/usage.db`, engine `session-opener`, last 48 h (2026-11-24 to 2026-11-26), rows with `rearm` = `rekey` (10 rows, 16.6 KB) or `activate` (8 rows, 14.6 KB). Several repeat inside ONE session id on ONE server: `01a216ec` had 6 rekeys on server `f3626f99` (19:17, 19:27, 19:33, 20:58 and more), `01a21546` had 4 on `a43faa31` and `cc3fee54`, `01a21972` had 2 activates and 1 rekey. These ids match live Codex thread ids in `list_sessions` (`codex:/home/marius/.codex:01a216ec-...`, `01a21546-...`, `01a21972-...`). Sessions `72b5fd28` and `01a213fe` (3 more activate rows) were not matched.

**Mechanism (read at the call site only):** `poll_rendezvous` (`src/server.rs` ~1505) calls `led.rekey(&session)` whenever `Rendezvous::poll()` reports a changed id; the `activate` cause is the blunt `led.clear(Activate)` when no companion rendezvous is active (`src/tools/config/mod.rs` ~341), which fires on every activation including a return to the home root. I did not read `Rendezvous::poll` or any Codex hook.

**Cause (verified 2026-11-26 at the bytes):** the companion hook stamps every server slot whose `ppid` is in its own ancestry (`codescout-companion/hooks/session-start.mjs:74`, `lib.mjs` `refreshLivenessStamp` and `ownAncestry`). The ancestry walk ends at the nearest Codex process. Under the Codex app-server one `codex` process (pid 165271) is the parent of EVERY thread server, in every project. At 21:52:33 all 15 live Codex slots in `~/.local/state/codescout/servers/` had `ppid` 165271 and the same `session` 01a219c6-6bea-..., `hook_source` resume, `hook_at` 21:52:33, in cwds as different as codescout, claude-plugins, report-poc, edproj/edproj-backend and transcriber. So a SessionStart in one thread stamps its id into all of them, and each server's `poll()` sees a changed session and calls `rekey`: the ledger is re-pointed at another thread's conversation and the opener re-sent. Each server's telemetry id stays its own, which is why one cc_session_id shows several rekeys.\n\n**Fix landed (claude-plugins a409dfe, local, not pushed):** `isSlotOfAnotherCodexThread` in `codescout-companion/hooks/lib.mjs`; the SessionStart scan skips a slot whose session is another thread's under a Codex host. Test: `session-start.test.sh`, "rendezvous (codex threads)", red before (sibling slot overwritten), green after; 109 `.mjs` tests and the liveness suite pass. **Not verified live:** a real Codex app-server after the plugin reload; the rekey rows in `usage.db` should stop. **Left open:** `refreshLivenessStamp` still refreshes `hook_at` of sibling slots under the same codex parent (it has no session id); it keeps a sibling's gate open but changes no session.\n\n**Not verified:** the effect on attribution of other server-side state keyed by the rendezvous session; and the fix. Candidate: for a Codex host, stamp only a slot whose `session` already equals the hook's session (or is empty); the `ppid` match cannot tell threads apart.

**Cost:** about 31 KB in 48 h on this machine, against 92 KB for the project_switch cause, which is fixed (4fa2382ef).

## Codex app-server retest (2026-11-29)

CodeScout d42a3a008adf525ba15cc7224597bbec1a1227f2 on experiments (patch-id 25121fca4e8f027531bbfc56937676e580c75d43) keys the bootstrap ledger by the native session root when the MCP call supplies it. The sibling-slot regression passed in both Rust gate lanes.

Ran paired ephemeral threads in stock Codex CLI 0.172.0 with two CodeScout child processes under one parent and an isolated XDG state directory. Used the app-server mcpServer/tool/call endpoint to call tree and captured the actual stdio metadata. With sessionId and threadId explicitly supplied to that endpoint, both threads received one opener on their first call. The old server at 3d8c2b05c then re-sent thread A's opener when its own slot was stamped, when a sibling stamp was injected, and when its own stamp was restored. A post-fix server built at 4ce2f3d44 with a dirty build sent no opener on any of the three subsequent calls. All four A usage rows carried its native session ID in both arms.

In the control without explicitly supplied metadata, stock Codex's experimental direct endpoint sent threadId but omitted sessionId. All three re-sends reproduced even on the post-fix server under the same injected stamps. That arm tests the direct endpoint and does not measure metadata on model-initiated tool calls. End-to-end coverage for callers that depend on the rendezvous slot still requires the companion.

The installed Companion 1.23.15 liveness hook refreshed a sibling's stale timestamp in the shared-parent regression (8 passed, 1 failed). Running the same suite from a disposable copy of claude-plugins:8f4e801f2b34ede92e0c85847d049fe7bfc0c051 (patch-id c4b8607bf0c02a976d45e1da471e98cf6dad0b43) passed all nine cases. The installed hook changed hook_at in this test, not the session ID. Keep this entry landed until the updated companion and server have been observed together after reload.

## Now

Measured 2026-12-11, `.codescout/usage.db`, rows of Codex clients whose session-opener delivery has `rearm` = `rekey`: 24 on 2026-11-26, 1 on 2026-11-27, none from 2026-11-28 to 2026-12-11 (about 7,000 Codex calls on 8 days; 9 sessions on 2026-11-28, 1 on each of the last three days). The installed Codex companion is 1.26.13. So the `rekey` half is seen fixed in real use.

The `activate` half is not: 3 re-sends on 2026-12-08, session `01a256ea-f27`, binary `9915ff144`, each on an explicit `workspace(action="activate")` of the home root. No Codex session has called `activate` since 2026-12-08 18:52, so the absence of later rows shows nothing. `105774ce6` (2026-12-11) fixes one path to this cause; whether it was that path is not known. Next: one Codex thread that activates its home root twice on a current server, then read its rows.

## Fix provenance

- **SHA:** `105774ce6be2e5a1fb284ce81ef5493e8d1981af` (`experiments`)
- **patch-id:** `beb5cf523852a89b64349d6f26a54c59822d05b0`

## Closed

Both halves are seen fixed in real use. `rekey`: no row from 2026-11-28 to 2026-12-26. `activate`: on 2026-12-26 one `codex exec` thread (01a2b03b-2910, codex-cli 0.179.0, companion 1.28.1, server 9a374b623) activated its home root three times; the opener came with the first call only, and the other calls hold no `rearm`. Before the fix each such activation sent it again (3 rows on 2026-12-08). Not run: two threads under one Codex app-server at the same time on this build. `refreshLivenessStamp` still refreshes `hook_at` of sibling slots, which changes no session.
