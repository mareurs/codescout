---
kind: entry
status: done
title: A door call written at the start of a line inside a heredoc body or a quoted string is read as a real door write, and names a false author
closed: 2026-11-20
created: 2026-11-20
direction: code-mode
entry_kind: residual
log:
- '2026-11-20 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-20 open -> done codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/trackers/ledgers/horizon/2026-11-18-the-doc-tool-leaves-the-mcp-surface-and-ledger-work-goes.md
status_since: 2026-11-20
---

`door_calls` (`scripts/write_targets.py`, landed `0a9becf4a`) finds a door call by `_DOOR`, which accepts a command start after `^`, `;`, `&`, `|`, `(` or a newline. A newline inside a heredoc body or a multi-line quoted string is not a command start, but the scan cannot tell. **Run, 2026-11-20:** `static_targets('Bash', {'command': "cat > notes.md <<'EOF'\ncodescout call doc '{\"action\":\"create\",\"rel_path\":\"docs/x.md\"}'\nEOF"})` returns `['notes.md', 'docs/x.md']`. The second path is only text in a note, yet the session that wrote the note is named an author of `docs/x.md`: the confident wrong name that `write_targets.py` exists to refuse. **Seen in the real corpus once:** a line of this session's own commit message that begins with `(codescout call doc '<json>')` matched `_DOOR`; its input did not parse, so it produced no target, which is luck.

The same weakness is already named for relocation verbs (`RELOCATORS`: "a relocation at the START of a line inside a heredoc body is indistinguishable from a command"), and `door_calls` inherits it. The guards of the landed change do not cover it: they cover `echo codescout call doc ...` and a heredoc that belongs to a later line, not a door call that sits inside another command's heredoc or quoted text.

**What closes it:** skip a `_DOOR` match whose start lies inside a heredoc body span of the same command (the span is found with the heredoc pattern the parser already has), with a test for the example above, and say in the comment that a multi-line quoted string is still read, or close that too by checking the quote state with `shlex` up to the match. **Not measured:** how often a real transcript holds such text; the corpus run found one line of it in 66 mentions.

**Closed 2026-11-20.** Fixed on `experiments`: SHA `982d32491`, patch-id `d0cf0307` (`git patch-id --stable`). `_in_shell_syntax` in `scripts/write_targets.py` scans the prefix of the command (single and double quotes, backslash, `#` comments, heredoc bodies of `<<` and `<<-`, quoted or not) and `door_calls` skips a match that sits in text. The multi-line quoted string is closed too, by the same scan. The example of this entry now gives `['notes.md']` and no longer `docs/x.md`. 22 new cases; 9 of 9 mutations of the scanner are caught. Gate green on that tree (FMT, CLIPPY, LEAN, DEFAULT, Python lane) and `tests/file-provenance.sh` 245 of 245. **Known loss, kept on purpose:** where the scan cannot tell it answers text, so the call is unknown: an apostrophe in unquoted text hides a later door call of that command, and `$(...)` and backticks are not entered. **Not measured again:** the corpus run was before the fix; a rerun when more sessions use the door is what gives a rate.
