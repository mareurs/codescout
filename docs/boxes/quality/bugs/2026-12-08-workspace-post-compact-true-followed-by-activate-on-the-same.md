---
kind: entry
status: fixed
title: workspace(post_compact=true) followed by activate on the same home root sends the whole bootstrap guide twice
anchors:
- src/tools/config/mod.rs sha256:ee1686ea11134d4a76d569b56714de8f4381db5add4e41753a39e3ba7a042891
closed: 2026-12-11
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 edited:unverified codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-11 landed -> fixed codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
severity: low
status_since: 2026-12-11
unverified: 'Not established: that the sequence the regression test reproduces is what produced the 2026-12-08 observation; no live session was run after the fix.'
---

## Symptom

Observed once, 2026-12-08, Claude Code with the companion plugin, one server process. After a compaction, `workspace(post_compact=true)` returned with the whole `project-activation-bootstrap` guide ("First call this session"). The next call, `workspace(action="activate")` on the home root, answered "nothing changed" and carried the whole guide again (1857 B at that time).

## Expected

`src/prompts/guides/workspace-state.md`: with the companion hook, a same-project activation keeps the set of guides already delivered.

## What is known

`ActivateProject` clears the whole guide ledger when `rendezvous_active()` is false (`src/tools/config/mod.rs`, the `led.clear(RearmCause::Activate)` branch). The server slot file of that session held a `hook_at` stamp, so it is not established that this branch ran. Cause unknown; not reproduced a second time.

## Resume

Reproduce with a tool-call test: post_compact, then activate on home, and read which `RearmCause` the ledger records.

## Now

A dispatcher test reproduced the duplicate on 2026-12-11. The parent received the bootstrap guide from `workspace(post_compact=true)`, a subagent made a tool call, and a fresh companion stamp arrived while the parent's guide ledger was parked. The next `workspace(action="activate")` on the home root restored the parent's ledger and returned the full guide a second time.

`poll_rendezvous` had copied liveness to the outgoing subagent ledger. The restored parent retained the earlier inactive value, so `ActivateProject` cleared its delivered topics with `RearmCause::Activate`. The dispatcher now copies liveness and the session-start source to the ledger adopted for the request before serving the tool.

The new regression failed on the duplicate guide body before the fix and passed in both Rust configurations in `./scripts/gate.sh --check`. The hookless fallback test also passed. The original report did not capture the order of the stamp and any subagent calls, so the historical trigger remains unconfirmed.

## Fix provenance

- **SHA:** `105774ce6be2e5a1fb284ce81ef5493e8d1981af` (`experiments`)
- **patch-id:** `beb5cf523852a89b64349d6f26a54c59822d05b0`

## Closed

Verified 2026-12-11 at `285903ea5`: `105774ce6` is in HEAD and the regression test `home_activation_after_post_compact_keeps_the_restored_parents_guides` passes.
