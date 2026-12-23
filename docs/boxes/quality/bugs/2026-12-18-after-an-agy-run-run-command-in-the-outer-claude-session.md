---
kind: entry
status: fixed
title: 'After an agy run, run_command in the outer Claude session gets agy''s session id: the companion SessionStart ancestry walk does not stop at agy'
closed: 2026-12-23
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-23 open -> fixed codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
related:
- '2026-12-17-run-command-claude-code-session-id-changes-to-an-agy'
severity: med
status_since: 2026-12-23
unverified: the cause was read in code by a triage agent (server.rs:2538-2548, invocation_context.rs:265, claude-plugins session-start.mjs:150 and lib.mjs:593, 670), not reproduced by the filer
---

**Symptom:** after a nested agy run, `$CLAUDE_CODE_SESSION_ID` in the `run_command` shell of the outer Claude Code session is agy's session id.

**Cause (as read by the triage agent):** the shell's id comes from a pid-keyed rendezvous slot (`src/server.rs:2538-2548`, `src/invocation_context.rs:265`). The companion SessionStart hook also runs under agy (`isAgyHost`, claude-plugins `lib.mjs:670`), and its ancestry walk stops only at a claude or codex process (`session-start.mjs:150`, `lib.mjs:593`). So agy's hook walks past agy and stamps the outer Claude server's slot.

**Prior case:** `docs/issues/archive/2026-09-24-a-nested-claude-session-hijacks-its-ancestor-sessions-codescout-server.md` (the same class for a nested Claude session).

**Fix shape:** S, in claude-plugins: stop the walk at an agy process, or skip the slot stamp when `isAgyHost()`.

**Re-check 2026-12-20 (read at HEAD, not reproduced):** the cause holds. `codescout-companion/hooks/session-start.mjs:150` and `hooks/lib.mjs` `ownAncestry` still break only on `isClaudeProcess || isCodexProcess`, and the stamping block has no `isAgyHost()` guard (it is used only for wording, scratch seeding and skill blocks); `hooks/core/lib-core.mjs:213` has the same two-process break. The server side is `poll_rendezvous` at `src/server.rs:1765`. The cite `src/invocation_context.rs:265` above is stale: the file is `src/tools/invocation_context.rs` and the slot logic is in `src/tools/rendezvous.rs` (`Rendezvous::poll`, :228).

**Friction:** [[2026-12-17-run-command-claude-code-session-id-changes-to-an-agy]].

## Closed

Fixed in claude-plugins `9af11293` (on its main, 2026-12-23): the ancestry walk of `hooks/lib.mjs` (`ownAncestry`) and of `hooks/core/lib-core.mjs` now ends at an agy process too, and `session-start.mjs` uses that one walk instead of its own copy. Read at the bytes 2026-12-24: `lib.mjs:632` breaks on `isAgyProcess`. Test: `linux: the walk stops at an agy process, so the session that started agy is not an ancestor` (`lib-core.test.mjs`, not run in this triage). The commit records a check with a real `agy -p` under a Claude session: the old hook replaced the outer id, the new one left it alone. The same defect was filed and closed there as `2026-12-23-companion-sessionstart-agy-started-from-another-agent-s`.
