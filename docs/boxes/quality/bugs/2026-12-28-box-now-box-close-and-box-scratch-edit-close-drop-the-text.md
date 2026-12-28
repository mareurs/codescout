---
kind: entry
status: open
title: box now, box close and box scratch edit/close drop the text on stdin and exit 0
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: med
status_since: 2026-12-28
---

**What happens** (run with the installed build `4f48d1c84`, scratch repository, text piped on stdin; every call exits 0):

| Call | Written | Said |
|---|---|---|
| `box k now <entry> some words` | the words; stdin is lost | nothing about stdin |
| `box k now <entry> some words -` | the text `some words -`, with the dash | "read the words after the entry as the text" |
| `box k close <entry> wontfix` | the status; the reason on stdin (JSON or plain) is lost | nothing |
| `box k close <entry> wontfix -` | the reason `-` | "read the words after the status as the reason" |
| `box k close <entry> wontfix because` | the words; stdin is lost | nothing about stdin |
| `box scratch edit <entry> --title T` (also with `-`) | the title; stdin is lost | with `-` only: "ignored \"-\"" |
| `box scratch close <entry> done` (also with `-`) | the status; the reason is lost | nothing, also with `-` |
| `box scratch close <entry> done some words` | the status; the words are lost | nothing |

**Expected:** a lone `-` is stdin in every verb that has a text, or is refused with the form that works; a call that leaves bytes on stdin unread says so and does not consume them (a `while read` loop may own them); words after the status of `scratch close` are the reason, as in `box close`.

**Works already:** `box k close <entry>` with `{"status": …, "text": …}` on stdin; `box k now <entry> -`; `--text <field> -` everywhere.

**Related:** 2026-12-28-box-edit-drops-the-json-on-stdin-when-a-flag-is-given-and, the same fault in `box edit`.
