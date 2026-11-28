---
kind: entry
status: fixed-verified
title: 'Closing a bugs-box entry takes a hand-made script: patch-id by hand, status plus whole-body rewrite through doc update, the Fix and Resume prose edited by regex; no close verb until box core part 2'
closed: 2026-11-28
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 5443bcbc-7b96-44df-a06c-1956269648bb
severity: low
status_since: 2026-11-28
tool: doc
---

## Re-measurement 2026-11-23, after the provenance verb

**Fix.** `codescout box bugs provenance <entry> <sha>…` writes the `## Fix provenance` section. Commits, each with its patch-id from `git show <sha> | git patch-id --stable`: `1e069db94` (`e411c91291aa9f8502d9cd8256ec83ae5cc946a6`), `11cb83ddd` (`71f6d8d3ca75aac5de73c2ef6b653a385cd564ad`), `08b5a133e` (`fab35e79b09a496b411d42fcf64fdf3079ef9cdf`), `c0dd96c86` (`f980770f17ad9773fd358bbda229a74b51bd83a6`).

**Probe.** `python3 scripts/friction-probe.py --split-at '2026-11-23 08:51:20'` (UTC, the build of the binary that carries the helper), corpus `.codescout/usage.db`. It cannot measure this friction: it leaves every `call:<tool>` row out, and the rows of this friction are `call:box`, `call:py` and `call:doc`. Its own output says the after arm (720 calls, 4 builds) needs 3.8 times more calls and that the delta must not be quoted.

**SQL instead.** `usage.db`, `tool_name in ('call:box','call:py')`, UTC, the retained window 2026-11-19 13:18 to 2026-11-23 09:50:
- 2026-11-22: 14 `call:py` rows run a hand-made close or patch-id script (1 failed). Bug closes through the core verb: 9 (2 failed). 2026-11-23 before the cutoff: 6 closes (2 failed). Of the 5 failed close and now rows since 2026-11-22, 4 are `--text` syntax refusals, not the patch-id. The fifth (row 412527) reads "in entry … of box bugs …" and I did not read it to the end.
- After the cutoff, to 09:50:59: 0 bug closes, 0 hand-made scripts, and 7 `provenance` runs (5 ok, 2 refused on purpose). All 7 are by the session that built the verb.

**Result: not verified.** There are no independent bug closes after the fix (n = 0), so neither the probe nor the SQL can show that a session closes a bug without a hand-made script. `fixed-verified` waits for a later window: re-run the SQL above and look for `close` rows of the `bugs` box with no `call:py` close script beside them. Not a measure of use, but a check of the output: the patch-ids the verb computed equal the hand-recorded ones on three real entries.

## Evidence (auto)


- row 406352 · run_command · - · 2026-11-22 11:21:09.466 · the heredoc `<<EOF` is unquoted, so the shell runs backticks and expands `$` in its body before codescout reads it — hint: Put the body after the command with a quoted delimiter, and keep the JSON in 
- row 406170 · read_file · il1_read_overlaps_symbol · 2026-11-22 11:12:26.157 · source range overlaps named symbol(s): 'LibrarianEnv' — hint: Use symbols(name='LibrarianEnv', include_body=true) to read the body directly. Pass force=true to read the raw line range anyway.
- row 406144 · call:doc · - · 2026-11-22 11:11:56.173 · no collection "bugs" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one
- row 406116 · call:py close_bug.py · - · 2026-11-22 11:11:29.021 · exit code 1: File "<path>", line 11, in <module> | r = codescout.doc.upd
- row 406104 · call:doc · unknown_enum_value · 2026-11-22 11:11:20.888 · unknown action 'help' — expected one of: find, get, create, update, move, delete, graft, link, graph, state_at, append_entry, update_entry, rekey_prefix, event_create, event_list, augment, gather, lis

## Closed

Core `codescout box <key> close <entry> <status>` and `codescout box bugs provenance <entry> <sha>...` (.codescout/box/scripts/quality/bugs/provenance.py, tested in test_provenance.py) replace the hand-made close script.
