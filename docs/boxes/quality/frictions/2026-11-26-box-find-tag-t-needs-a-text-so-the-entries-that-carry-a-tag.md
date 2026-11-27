---
kind: entry
status: fixed-verified
title: box find --tag T needs a text, so the entries that carry a tag cannot be listed on their own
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
tool: box find
---

What happened: `codescout box find --tag probe` answered `NOT DONE: find needs a text to look for`. A tag filter alone would be the natural index of one kind of entry across every box. The workaround is a word every entry holds (`find "Measures" --tag probe`).
Cost: 1 failed call, and an index command that depends on a word in the bodies.
Idea: with `--tag` and no text, list every live entry that carries the tag.

## Evidence (auto)

- row 474772 · run_command · - · 2026-11-26 23:07:17.948 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"title\":\"$2\",\"kind\":\"probe\",\"f — hint: Put the body after the command with
- row 474516 · edit_file · il2_structural_edit · 2026-11-26 22:52:54.925 · edit[2]: edit contains a symbol definition ("fn ") — use symbol tools for structural changes — hint: Batch aborted — structural edits at index(es) [2] must use edit_code. Edits that would have applied
- row 474514 · references · - · 2026-11-26 22:52:41.622 · LSP request timed out after 30s: textDocument/references — hint: The server did not respond in time. This is common during cold start or heavy indexing; retry in a moment.
- row 474427 · grep · invalid_regex · 2026-11-26 22:50:19.934 · invalid regex: regex parse error: names \{\} collections|names {} collections|pass the address of the one you mean ^ error: repetition quantifier expects a valid decimal — hint: patterns are full rege

## Closed

Fixed in 778d15391. `codescout box <key> find --tag T` with no text now lists every entry that carries the tag (as `list --tag` does). The scope line says the entries "carry the tag", a note says no text was given, and no entry shows a matching line. No text and no tag is still refused.

Evidence: a new unit test (an entry with a body line, so an empty text would match it) and the old refusal test, now narrowed to "no text and no tag". Two mutants fail the new test: `find_args` refuses a tag with no text again, and `first_matching_line` without its empty-needle guard. A first run of the second mutant survived, because the test entries had no body; the test now gives one entry a body. The `cli::boxes::read` lib tests pass (101), and the `cli_box -- find` tests passed on the code before the test-only edit.

Limits: the full gate was not re-run after this change. The binary on PATH may be older than HEAD, so a `codescout box ... find --tag` run by hand was not repeated.
