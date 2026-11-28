---
kind: entry
status: fixed-verified
title: references times out after 30 s on a cold language server and gives no fallback
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 7709ca50-4bd6-4cbc-8e55-c873bf6b95ba
severity: low
status_since: 2026-11-28
tool: references
---

What happened: `references(symbol=resolve, path=src/librarian/lifecycle/collection.rs)` answered `LSP request timed out after 30s: textDocument/references` right after an MCP restart. I fell back to `grep` for the callers.
Cost: 1 call, and a caller list from grep that does not distinguish a call from a mention.
Idea: on a timeout, say whether the server is still indexing and offer the grep-based fallback in the hint.

## Evidence (auto)

- row 474772 · run_command · - · 2026-11-26 23:07:17.948 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"title\":\"$2\",\"kind\":\"probe\",\"f — hint: Put the body after the command with
- row 474516 · edit_file · il2_structural_edit · 2026-11-26 22:52:54.925 · edit[2]: edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: Batch aborted — structural edits at index(es) [2] must use edit_code. Edits that would have applied
- row 474514 · references · - · 2026-11-26 22:52:41.622 · LSP request timed out after 30s: textDocument/references — hint: The server did not respond in time. This is common during cold start or heavy indexing; retry in a moment.
- row 474427 · grep · invalid_regex · 2026-11-26 22:50:19.934 · invalid regex: regex parse error: names \{\} collections|names {} collections|pass the address of the one you mean ^ error: repetition quantifier expects a valid decimal — hint: patterns are full rege

## Closed

Fixed in 7475d4faa (patch-id 17147032132b), 3a0d71813 (patch-id b127ce5f0eb4) on experiments, reviewed by an Opus reviewer and green in the gate: Addressed all three findings in a new commit. timeout_with_fallback now takes the message from the inner RecoverableError (downcast_ref, falling back to to_string), so the client's generic "retry in a moment" hint no longer appears in the message next to the new hint. The call_graph suggestion is no
