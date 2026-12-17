---
kind: entry
status: fixed
title: 'missing_required_param names one symptom for three causes: an undefined path in agent script code, a start_line string read as no start_line, a mangled edits argument read as no path'
anchors:
- src/tools/read_file.rs sha256:ba58d85759f4486ac28d8dcd4d3356f547abd5f194ab12cfcd07e8ac64592c18
- src/fs/mod.rs sha256:4ce3f0897df7eb816a0b1ab3f043ef049b6accc8aef85c3b356a1f9e757d671a
closed: 2026-12-17
created: 2026-12-16
entry_kind: bug
log:
- '2026-12-16 open created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 open -> landed codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 edited:unverified codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 edited:title codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: med
status_since: 2026-12-17
---

## Summary

`missing_required_param` is the family of `scripts/friction-probe.py` with the worst recovery cost among the families it lists: 164 MCP rows in the 30-day window, an immediate-repeat rate of 38.4% (63 of 164), and 13 rows (7.9%) that never recover. The family has 176 rows in all (12 more are `codescout doc` door rows). It gives one message ("a parameter is missing") for several causes, and one loop dominates the `read_file` count. Three causes are visible in `input_json`.

## Symptom

```
missing required parameter 'path' — hint: read_file(path="src/x.rs") — or read a buffer: read_file(path="@tool_abc").
end_line provided without start_line — hint: Pass start_line (end_line defaults to start_line+49), or pass both for an explicit range.
missing 'path' parameter — hint: edit_file(path="src/x.rs", old_string="...", new_string="...").
```

## Reproduction

Measured, not reproduced. `git rev-parse HEAD` at filing: `3ea16e23dc26078210642118f0225ee23fd643ae`.

```sh
sqlite3 .codescout/usage.db "SELECT tool_name, date(called_at), substr(input_json,1,160) FROM tool_calls WHERE err_family='missing_required_param' ORDER BY called_at DESC;"
```

All 176 matching rows carry `input_json`.

## Root cause

Three causes, each read from the stored input. Cause 1 drives the repeat rate; causes 2 and 3 are still live.

1. **One agent script, not a loop (read_file, 62 rows). Not a codescout fault.** Session `39257661-652d-40e2-8e09-5b3542c6a39e` is a Claude Code session (`f86f7e50-b848-4a75-b974-11862c9f400e`) whose subagents ran a `REPL` tool: JavaScript that calls `cs("read_file", {...})`. The 62 rows are two events, read from the subagent transcripts under `~/.claude/projects/-home-marius-work-claude-claude-plugins/f86f7e50-…/subagents/`:
   - 60 rows, 12:22:34 to 12:22:49 (15 s, not 23 minutes), subagent `agent-adab55d0e07d5aace`. The code was `const fnBuf = fnr.output_id;` then `for (let k = 0; k < 60; k++) { await cs("read_file", {path: fnBuf, json_path: `$.symbols[${k}]`}) … }`. `fnr` was a string, so `fnBuf` was `undefined` (the script logged ` string`). `JSON.stringify` drops an `undefined` value, so every call reached codescout with `json_path` and no `path`. The loop stopped only on `'out of bounds'`, not on the `missing required parameter 'path'` answer, so it ran its 60 steps, parsed each error object as a symbol, and ended with `fnAll.length === 60` and no `Function` entries.
   - 2 rows, 11:59:53 to 11:59:56 (`{"workspace":…}` only), subagent `agent-a50afbaca6588482a`, also a `REPL` call that returned the same error. I did not read the variable that was undefined there.
   Codescout's answer was right and carried the buffer form. A guess of the last handle is not one correct reading, and here it would have returned the wrong data silently. The 60 consecutive same-tool rows very likely make up most of the 63 immediate repeats in the family; I did not recompute the rate without them.
2. **A numeric string with trailing text (read_file, `end_line` message).** 2026-12-15: input `{"start_line":"140. ","end_line":160,"path":"src/cli/boxes/changes.rs",…}`. The value `"140. "` does not parse as a line number. The refusal then reads `end_line provided without start_line`, which is false: the agent sent a `start_line`. Tests pin the refusal of an invalid start (`src/tools/read_file.rs:5238`, `src/tools/read_file_buffer_edge_tests.rs:1919`), so the refusal is intended; the message is wrong. The 18 earlier rows of this message (2026-11-17 to 2026-11-28) are a different cause: `end_line` sent alone. The test name at `read_file_buffer_edge_tests.rs:1919` says `end_line` alone now reads from line 1; I did not verify that.
3. **A mangled `edits` argument (edit_file, `path` message, 16 rows).** 2026-12-15: input `{"edits":"[{\"new_string\">\"", "old_string":""}`. The `edits` value is a string that holds broken JSON, and `path` is absent. The error reads `missing 'path' parameter` (`src/fs/mod.rs:515`, `get_path_param`) and does not say that `edits` was unreadable. I read 6 of the 16 inputs: 2026-12-15 (2), 2026-12-13, 2026-12-12, 2026-12-08 (2). Some show doubled escapes (`\\\\n`).

By tool (176 rows): `read_file` 83, `edit_file` 50, `call:doc` 12, `doc` 11, `workspace` 6, `edit_code` 5, `references` 4, `memory` 4, `create_file` 1. By client: `claude-code` 163, no client 7, `door` 5, `vscode-agent-host` 1.

## Evidence

`edit_file` rows by message kind: `heading` 20 (last 2026-11-28), `path` 16 (10 since 2026-12-01), other 12, `body` 2. `read_file` rows: `path` 64 (63 since 2026-12-01), `end_line` alone 19 (1 since 2026-12-01).

The accepted ADR `2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and` says a tool repairs an input that has one correct reading and notes the correction. Causes 2 and 3 are inputs with one visible reading that the tool refuses.

## Fix

Causes 2 and 3 are fixed on branch `fix/missing-required-param-messages`. Cause 1 is not.

- **Cause 2.** `optional_u64_param` (`src/tools/core/params.rs`) drops sentence punctuation (`.` `,` `;` `:`) after the digits, so `"140. "` reads as 140 for every tool that takes a count. When a `start_line` still has no reading (`"two"`, `-1`) beside an `end_line`, `read_file` now says `start_line "two" is not a line number` instead of the false `end_line provided without start_line` (`end_without_start` in `src/tools/read_file.rs`, used by the real-file and the buffer path).
- **Cause 3.** `edit_file` checks for an unreadable `edits` before it reports a missing `path`. The refusal names `edits` first and adds that the call has no `path` either (`unreadable_edits(given, path_missing)`).
- **Family.** Both new refusals map to `invalid_param_shape` in `normalize_err_family` (`src/usage/db.rs`). The old `read_file` text mapped to `missing_required_param`, so the family count of this bug falls by design: read it with that in mind.
- **Cause 1 (no codescout change).** The inputs are read: an `undefined` path in agent JavaScript, dropped by `JSON.stringify`. The refusal already named the missing `path` and gave the buffer form. Not inferring a handle is deliberate (see Root cause).

## Tests added

- `optional_u64_param_ignores_trailing_sentence_punctuation` (`src/tools/core/tests.rs`)
- `read_file_reads_a_start_line_that_carries_trailing_punctuation`, `read_file_names_a_start_line_that_is_not_a_number` (`src/tools/read_file.rs`)
- `a_broken_edits_string_with_no_path_is_named_as_the_fault`, `a_call_with_no_path_and_no_edits_still_reports_the_missing_path` (`src/tools/edit_file/tests.rs`)
- Two `err_family` rows in `src/usage/db.rs`.
- Changed: three tests that pinned the old `end_line provided without start_line` text for `start_line: -1` now pin the new text.

RED run: 5 of the 7 targeted tests failed before the change (the other two are guards that passed). After it, `cargo test --lib -- tools::core tools::read_file tools::edit_file usage::` gave 967 passed, 0 failed.

## Resume

All three causes are read. Causes 2 and 3 are fixed in `29e766b53`; cause 1 needs no codescout change. After the next release, count `read_file` and `edit_file` rows by message and family: rows of causes 2 and 3 should leave `missing_required_param` and appear under `invalid_param_shape`. Count the remaining `read_file` `path` rows outside session `39257661-…`: before the fix there were 2. Then set this bug `fixed` (run `codescout box bugs provenance <entry> 29e766b53` first). The repeat rate of 38.4% and the 7.9% that never recover were measured with the 60-row burst inside; read them with that in mind.

## Fix provenance

- **SHA:** `defb4481b3c5e1a1aa9fa22e4b5ee2e1cbba4818` (`experiments`)
- **patch-id:** `7de1e3fbf77921a823e4fdc7132f0b99a432b2ee`

## Closed

Verified 2026-12-17 on HEAD 0fb7ddf6d: defb4481b is in HEAD; the tests of Tests added pass in a full nextest --lib run (13210 passed). Cause 1 (an undefined path in agent script code) needs no codescout change, as the Fix section says.
