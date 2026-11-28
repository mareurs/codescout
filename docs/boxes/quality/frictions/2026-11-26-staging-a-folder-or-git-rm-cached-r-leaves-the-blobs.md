---
kind: entry
status: fixed-verified
title: Staging a folder, or git rm --cached -r, leaves the blobs unattributed, so commit-mine and the foreign-index hook refuse a commit of my own files
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 7709ca50-4bd6-4cbc-8e55-c873bf6b95ba
severity: med
status_since: 2026-11-28
tool: run_command
---

What happened: I staged files with `git add <dir>` and removed old paths with `git rm --cached -r <dir>`. commit-mine.sh then reported those paths as UNATTRIBUTED (`-`), left them staged, and said a rename spans two owners; a plain pathspec commit failed with 'refuse an index commit carrying another session's staged paths'. It happened 3 times in one session and cost about 6 calls each time (diagnose, reset, restage, retry).
What worked: `git add <exact file path>` and `git rm --cached <exact file path>`, one path per call. A second `git add` of the same blob does not fix it; the content must change.
What is missing: the refusal says one of the paths 'can be your own hunk' but not that the folder form is the cause. A one-line hint would save the loop: 'stage each path by name, in its own call'.

## Evidence (auto)

- row 474772 · run_command · - · 2026-11-26 23:07:17.948 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"title\":\"$2\",\"kind\":\"probe\",\"f — hint: Put the body after the command with
- row 474516 · edit_file · il2_structural_edit · 2026-11-26 22:52:54.925 · edit[2]: edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: Batch aborted — structural edits at index(es) [2] must use edit_code. Edits that would have applied
- row 474514 · references · - · 2026-11-26 22:52:41.622 · LSP request timed out after 30s: textDocument/references — hint: The server did not respond in time. This is common during cold start or heavy indexing; retry in a moment.
- row 474427 · grep · invalid_regex · 2026-11-26 22:50:19.934 · invalid regex: regex parse error: names \{\} collections|names {} collections|pass the address of the one you mean ^ error: repetition quantifier expects a valid decimal — hint: patterns are full rege

## Closed

Fixed in 97515c87b (patch-id 915e3ac6dd9c), 123544b4c (patch-id a5ead143dd7b) on experiments, reviewed by an Opus reviewer and green in the gate: Both refusals now say to unstage first with `git reset -q -- <file>`. They then say to stage by exact file name, and the pre-commit text adds that a repeat add of identical content records nothing. I rejoined the short, broken line in commit-mine.sh. I added tests that reach the YOUR ACK CANNOT CLEA
