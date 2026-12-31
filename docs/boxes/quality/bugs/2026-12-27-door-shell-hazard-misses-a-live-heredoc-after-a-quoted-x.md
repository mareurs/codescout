---
kind: entry
status: fixed
title: door_shell_hazard misses a live heredoc after a quoted <<X, after an apostrophe in a comment, and with a digit-led delimiter
claimed_by: door-shell-hazard-lexer
closed: 2026-12-31
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-31 open -> taken codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-31 edited:claimed_by codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-31 taken -> landed codescout:30b5c1e3-98a7-498f-8770-163e8df74e53'
- '2026-12-31 landed -> fixed codescout:30b5c1e3-98a7-498f-8770-163e8df74e53'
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

## Fix provenance

- **SHA:** `442c69fa48cb1134e3db914d4fe206e593bf8fee` (`door-shell-hazard-lexer`)
- **patch-id:** `546c004d4a144ce00a016080a42b669fd14da7b0`
- **SHA:** `51817ac7e13e0d7f6662316da09f61f1fac2c8a9` (`door-shell-hazard-lexer`)
- **patch-id:** `e3ebb49cd0d9aad588edfafd1967e786ba82d921`
- **SHA:** `dee19ab26a50d94614c657775c3cc6a2d4e5e032` (`door-shell-hazard-lexer`)
- **patch-id:** `5d3c56c39586b21c672bce2fffbd39c198a45e8a`
- **SHA:** `f7dec03fb6ddafcff7ad819c0d67b7ff80169555` (`door-shell-hazard-lexer`)
- **patch-id:** `0086395f97157813b8af198ec5577b3a73773b6e`
- **SHA:** `2331d5e723514e688eb2bf4d3e0eee6408af3ec1` (`door-shell-hazard-lexer`)
- **patch-id:** `35d456bb9832059670476818bd4bade624d74b7a`
- **SHA:** `10a6f33e42b14b085f51575a32bd06acb6ea6777` (`door-shell-hazard-lexer`)
- **patch-id:** `389e35454560e6c3562b97349ff799322ca357ee`
- **SHA:** `3cddb6231e984d522a0fb372e9f4f19f02e0c54e` (`door-shell-hazard-lexer`)
- **patch-id:** `c919983f93cec395cc620be8bcee10f4305d80f3`
- **SHA:** `eb213d01a5431849847f910a3ce83c36b1657a77` (`door-shell-hazard-lexer`)
- **patch-id:** `4102d69586fad8dab249189942cd66e7b4f816cd`
- **SHA:** `df7f608ee677e03c7b07f59e28949a5f2eb0d48c` (`door-shell-hazard-lexer`)
- **patch-id:** `06821f9365d8d3a19deae03cdd9d28ffd123bf28`
- **SHA:** `ba1aa12c355ee8feff298f4ebbaceb7917b17565` (`door-shell-hazard-lexer`)
- **patch-id:** `c12a2b68cf3b893af96cc8f171e2466ef3654875`
- **SHA:** `66927f118ec22df9cfb0bc2c68e133032ac82cb7` (`door-shell-hazard-lexer`)
- **patch-id:** `7ed768e9740463d34b32e127851f3b5827e3504f`

## Closed

Both halves are committed on their branches, `door-shell-hazard-lexer` here and `door-shell-guard-js-twin` in claude-plugins (dc8f94a4, 7a4e7c06, 978197cb, a936e3d4, 3d164f09, d8a8c827, f80660c, 7d82a00e, 1b5c46ee). When this was written, claude-plugins had merged the twin (up to a6a505b8; seven rare shapes stay, see [[2026-12-31-size-the-js-door-guard-still-passes-seven-rare-shapes-that]]), and `experiments` the branch here up to f552a18d1.

**Rust:** one lexer, `scan_shell` in `src/util/path_security.rs`, replaces the opener regex and the quote toggle. It reads quotes, `#` comments, `$'…'`, `$(…)`, `<(…)`, backticks, `${…}` and arithmetic, takes any delimiter word, several heredocs on a line, and the exact terminator. The three shapes and the other shapes of the entry are refused now, except the one below.

**Checked:** about 6,000 random commands against real `sh` (bash 5.3) at 66927f118, 0 different verdicts. An independent review compared ba1aa12c3 with f7dec03fb on 502,018 recorded commands, 0 different verdicts, and with `sh` on 27,000 generated ones; the two regressions that it named are fixed in 66927f118.

**Still passes, on purpose:**
- JSON glued from quotes (`'{"id":"'"$ID"'"}'`): the usual way to insert a value.

The "Not read" list of `scan_shell` names what the lexer still misreads.

**Same cause, fixed on the way:** the commit-message backtick gate (2756443e7), the source-file and IL3 gates (050acd1fe) and the tee splice (43d1ba866) read an apostrophe in a comment as a quote.
