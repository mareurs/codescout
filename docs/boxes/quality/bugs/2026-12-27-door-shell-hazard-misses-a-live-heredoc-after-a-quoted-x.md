---
kind: entry
status: taken
title: door_shell_hazard misses a live heredoc after a quoted <<X, after an apostrophe in a comment, and with a digit-led delimiter
claimed_by: door-shell-hazard-lexer
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-31 open -> taken codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-31 edited:claimed_by codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
severity: low
status_since: 2026-12-31
---

**Symptom:** the gate of `run_command` that refuses a `codescout call|box|doc create|doc update` command whose text the shell would expand passes three shapes in which bash does run a live backtick or `$(`:

1. `echo 'use <<X'` on a line before the real heredoc: the line scan takes the quoted `<<X` as an opener and drops the lines after it, the door call included.
2. an apostrophe in an earlier comment (`true # the box's entries`): the quote toggle stays open, so the later `<<EOF` is not seen.
3. a delimiter that starts with a digit (`<<1`): the opener pattern wants a letter or `_`.

**Seen:** 2026-12-28, probed in bash 5.3 with `codescout` replaced by a printing function, on the JavaScript twin of the gate (the companion plugin's pre-tool guard). The Rust scan (`strip_heredoc_bodies`, `heredoc_opener`, `door_shell_hazard` in `src/util/path_security.rs`) has the same pattern and toggle by reading; it was not run.

**More shapes, reported by the review and the build of the twin on 2026-12-28 (not run again here):** `echo $'don\'t'` or `"$(echo "it's")"` before the door call; an apostrophe in a `<<\A` body; `# <<EOF` directly above a real `<<EOF`; a door call inside `"$(…)"`; `--body` + backslash-newline + `"…"`; a JSON word glued from single-quoted and double-quoted parts; a quoted opener whose line leaves a quote open, then a live JSON word; `<<` + backslash-newline + `EOF`; a quoted word that holds `cat <<EOF` with an indented `EOF`, which hides a later door call.

**Field:** no case known. Each needs a rare shape together with a forgotten quote.

**Wanted:** the scan skips quoted text and comments when it looks for an opener, and takes any delimiter word. Fix both guards together.
