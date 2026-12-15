---
kind: entry
status: fixed-verified
title: box edit refuses --title, a flag that add takes; the title needs a JSON argument
closed: 2026-12-15
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-15 inbox -> fixed-verified codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
session: 5096a360-12a5-4ffd-b225-3ed00704000f
severity: low
status_since: 2026-12-15
tool: box
---

**What happened (2026-12-14):** `codescout box context-engineering/composition edit <entry> --title "buffer-query-example: two ways to query a buffer"` answered `NOT DONE — --title is not a flag of edit; a flag that follows is not guessed at, because its value would be read as text`. `codescout box <key> add` takes `--title`. The fix was `edit <entry> '{"title":"..."}'`, found after `help edit`.

**Cost:** 2 extra calls (the refusal, then `help edit`).

**Why it pulls off the flow:** `add --title` teaches the flag; `edit` takes the same word only inside JSON. The refusal is right that it must not guess, but it does not say the JSON form that sets a title.

**Possible fix (not tried):** the refusal names the call that works: `edit <entry> '{"title":"..."}'`.


## Evidence (auto)

- row 601612 · run_command · - · 2026-12-14 11:24:31.521 · the JSON argument is in double quotes, so the shell runs backticks and expands `$` in it before codescout reads it: {\"fields\":{\"ships\":\"$v\"}}" 2>&1 | — hint: Put the body after the command with 

## Closed

Fixed on experiments (7a621541d): edit takes --title; gate green.
