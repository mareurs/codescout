---
kind: entry
status: open
title: 'get-guide-box-first: stamp the box card under the ledger key, not the process env'
created: 2026-11-25
entry_kind: win
log:
- '2026-11-25 open created codescout:c6dc4459-895d-4837-9962-75038cf4c23d'
status_since: 2026-11-25
---

**What the scout read:** the plan's `stamp_box_card` takes the session id from `GuideLedger::key()`; `core::Session::from_env()` (what the box CLI uses) reads `CLAUDE_CODE_SESSION_ID`. Memory `claude-code-mcp-env` (lifecycle matrix): after `/clear` the server process keeps the OLD env id while the ledger is rekeyed to the new conversation.

**Match, with one refinement:** the plan was right to use the ledger key. It said nothing of why, and an implementer who "fixes" it to `Session::from_env()` for symmetry with the CLI would stamp the old conversation's file after `/clear`.

**Counterfactual:** the new conversation would never see the card re-printed as seen, and the CLI would print the card again or, on the other side, never. That is the suppression direction the memory calls unsafe. Added the reason to Task 3 and a test, `a_rekeyed_ledger_stamps_the_new_conversation`, that pins it without an environment variable.

**Also read, no gap:** `GetGuide` schema enum is `GUIDE_TOPICS` today (Task 2 changes it); the companion hook has a bug-line branch (`hasBugsBox`) whose fallback still says `doc(action="find", kind="bug")`: out of scope for step 1, a later companion pass.
