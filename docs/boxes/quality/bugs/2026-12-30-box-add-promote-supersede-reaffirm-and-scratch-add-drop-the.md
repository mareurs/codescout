---
kind: entry
status: open
title: box add, promote, supersede, reaffirm and scratch add drop the text on stdin and exit 0
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
severity: med
status_since: 2026-12-30
---

**What happens** (run on 2026-12-30 UTC with the installed build `7508faf3e`, throwaway repository, separate HOME, a marker text piped on stdin, no `-` and no `--text`; every call exits 0):

| Call | Written | Said about stdin |
|---|---|---|
| `box k add --title T` | an entry with the unfilled `## Entry template` | nothing; the answer says "no body was given" |
| `box k promote <entry> --to b/c` (also with `--title T`) | the entry with its old body | nothing |
| `box k supersede <old> --title T` | the new entry; the old one is closed | nothing |
| `box k reaffirm <entry>` | the reaffirmation; the reason is lost | nothing |
| `box scratch add --title T` | an entry without the text | nothing |

Controls in the same run: `box k now <entry> -` writes the marker; `now <entry> words` and `close <entry> done words` print "stdin was not read; …".

`box k end` and `box scratch promote` are silent too, but they take no text, so no text of theirs can be lost.

**Cause (read):** `unread_note` in `src/cli/boxes/mod.rs` gives a note for `edit`, `now` and `close` only, and `None` for every other verb. `unread_note` in `src/cli/boxes/scratch.rs` decides for the scratch verbs.

**Expected:** as in [[2026-12-28-box-now-box-close-and-box-scratch-edit-close-drop-the-text]]: a call that leaves bytes on stdin unread says so, names the form that works, and does not consume them (a `while read` loop may own them).

**Not checked:** Windows; the `--json` answers; `add` with a JSON argument beside a text on stdin.
