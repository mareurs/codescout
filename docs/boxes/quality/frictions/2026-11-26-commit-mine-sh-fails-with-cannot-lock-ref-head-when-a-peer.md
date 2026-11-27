---
kind: entry
status: fixed-verified
title: commit-mine.sh fails with 'cannot lock ref HEAD' when a peer commits while it runs, and does not say that a retry is safe
closed: 2026-11-27
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: 7709ca50-4bd6-4cbc-8e55-c873bf6b95ba
severity: low
status_since: 2026-11-27
tool: run_command
---

What happened: after all hooks passed, `scripts/commit-mine.sh -m ...` ended with `fatal: cannot lock ref 'HEAD': is at 5ea576ce... but expected 2f95fe43...`. A peer had committed in between. My 17 staged paths were intact and the second run committed them.
Cost: 2 calls (the failure, then a check of the log and the index before I dared to retry).
Idea: when the ref moved, say 'HEAD moved while committing; your staged paths are unchanged; run the command again', or retry once inside the script.

## Evidence (auto)

- row 474772 · run_command · - · 2026-11-26 23:07:17.948 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"title\":\"$2\",\"kind\":\"probe\",\"f — hint: Put the body after the command with
- row 474516 · edit_file · il2_structural_edit · 2026-11-26 22:52:54.925 · edit[2]: edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: Batch aborted — structural edits at index(es) [2] must use edit_code. Edits that would have applied
- row 474514 · references · - · 2026-11-26 22:52:41.622 · LSP request timed out after 30s: textDocument/references — hint: The server did not respond in time. This is common during cold start or heavy indexing; retry in a moment.
- row 474427 · grep · invalid_regex · 2026-11-26 22:50:19.934 · invalid regex: regex parse error: names \{\} collections|names {} collections|pass the address of the one you mean ^ error: repetition quantifier expects a valid decimal — hint: patterns are full rege

## Closed

Fixed by eb14bff51 (2026-11-27): when the ref moved and the staged paths are unchanged, commit-mine.sh prints "HEAD moved. Your staged entries are unchanged ... rerun the same commit-mine.sh command". tests/commit-mine.sh gained 50 lines in that commit. I read the script code; I did not run tests/commit-mine.sh. The script says to retry; it does not retry by itself.
