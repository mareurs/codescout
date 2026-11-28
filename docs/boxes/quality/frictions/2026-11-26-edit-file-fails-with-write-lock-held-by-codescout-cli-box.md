---
kind: entry
status: fixed-verified
title: edit_file fails with 'write lock held by codescout-cli box bugs edit' and advises messaging the holder, which a short CLI call cannot receive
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
tool: edit_file
---

What happened: an `edit_file` on docs/PROBES.md answered `write lock held by codescout-cli box bugs edit`, 'Held for 5s. Message the holder rather than retrying'. The holder was another session's CLI call that ended within seconds; the same edit passed on the next call.
Cost: 1 failed call.
Idea: for a lock held by a short-lived CLI process, the hint should say 'retry in a few seconds'; keep the 'message the holder' advice for a long lock such as reindex.

## Evidence (auto)

- row 474772 · run_command · - · 2026-11-26 23:07:17.948 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"title\":\"$2\",\"kind\":\"probe\",\"f — hint: Put the body after the command with
- row 474516 · edit_file · il2_structural_edit · 2026-11-26 22:52:54.925 · edit[2]: edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: Batch aborted — structural edits at index(es) [2] must use edit_code. Edits that would have applied
- row 474514 · references · - · 2026-11-26 22:52:41.622 · LSP request timed out after 30s: textDocument/references — hint: The server did not respond in time. This is common during cold start or heavy indexing; retry in a moment.
- row 474427 · grep · invalid_regex · 2026-11-26 22:50:19.934 · invalid regex: regex parse error: names \{\} collections|names {} collections|pass the address of the one you mean ^ error: repetition quantifier expects a valid decimal — hint: patterns are full rege

## Closed

Fixed in 6159ca647 (patch-id 4b49bea506c2) on experiments, reviewed by an Opus reviewer and green in the gate: All three items fixed in one commit.  1. checkout.lock: IGNORED_AT_ACTIVATION is now [&str; 8] and adds .codescout/checkout.lock and .codescout/checkout.lock.holder. The three pinning tests in src/memory/mod.rs are updated, and the loop test is the proof (both names must appear exactly once). I did 
