---
kind: entry
status: fixed
title: box add, promote, supersede, reaffirm and scratch add drop the text on stdin and exit 0
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
- '2026-12-30 open -> landed codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
- '2026-12-30 landed -> fixed codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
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

## Fix provenance

- **SHA:** `d5c4f1eafe6c04140925066f53af7e21d9bd80f0` (`experiments`)
- **patch-id:** `b2f9d02ebe5bdf534e4a1c1f36ea40265e38c3d7`
- **SHA:** `e1b2197f16303a3c622e5f468c7728e404186e6a` (`experiments`)
- **patch-id:** `60a7828fd53567251fa495d7be63f26247de85fd`

## Closed

Merged into `experiments` as `476c0f7da` on 2026-12-31; not pushed, not installed. The five verbs print the note that `edit`, `now` and `close` print. For a new entry it names `now <new entry> -`, not `edit --text body -`: that call deletes the `**Supersedes:**` or `**Promoted from:**` line (found by an independent review of the first version). A call that already gives its text gets no note; a call that wrote and then failed (exit 1) gets it.

Verified on the merged code: `cli_box` 452 and `cli_box_scratch` 19 passed, lib tests of `cli::boxes`, `run_command` and `path_security` 2990 passed, clippy `--lib --tests` clean; 8 of 8 mutants killed. Clippy with `--no-default-features` was clean before the merge of `experiments`. Not run: `gate.sh`, a second review of `e1b2197f1`, the new note in an installed build. Known and left: JSON piped to `add` beside flags gets a note that speaks of a text, and `scratch add --title help` gets no note.
