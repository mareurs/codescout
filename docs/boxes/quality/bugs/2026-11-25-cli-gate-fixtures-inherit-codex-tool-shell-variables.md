---
kind: entry
status: fixed
title: CLI gate fixtures inherit Codex tool-shell variables
anchors:
- tests/cli_box.rs#the_json_skeleton_view_carries_the_lines_in_one_object sha256:d30509494014d4186c634e50a281beafa64a3d5831cc8cf111aeca51f932fae5
- tests/cli_py.rs#every_uv_call_runs_without_config_in_the_container_with_no_uv_variables sha256:87cdc88c610f4d06fbbb69f6768ae710755501d29ec18317669db4f50c0569d6
closed: 2026-11-26
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:anonymous'
- '2026-11-26 open -> landed codescout:anonymous'
- '2026-11-26 landed -> fixed codescout:anonymous'
status_since: 2026-11-26
---

## Summary

Two CLI integration tests read inherited session environment in ways that make the repository gate fail in a Codex tool shell.

## Symptom

`the_json_skeleton_view_carries_the_lines_in_one_object` fails its empty-stderr assertion when the embedding alias emits a deprecation warning. `every_uv_call_runs_without_config_in_the_container_with_no_uv_variables` reports four calls where the recorder wrote two.

## Reproduction

Run `./scripts/gate.sh --check` from a Codex tool shell at `4592bc43034350b8c4f3983ccb6416728125cfb2`, with `CODEX_TOOL_CALL_ID` present and `CODESCOUT_EMBEDDER_URL` effective. Both tests failed in both Rust configurations on 2026-11-25.

## Root cause

`tests/cli_box.rs:10187` checks all stderr, including configuration warnings inherited by the subprocess. `tests/cli_py.rs:2456` splits the recorder's complete text on `CALL`, which also occurs in the `CODEX_TOOL_CALL_ID` variable name logged once per call.

## Evidence

The lean failure log showed a deprecation warning for `CODESCOUT_EMBEDDER_URL`. The fake uv log contained one `CALL <venv>` line, one `CALL <pip>` line and two `ENV CODEX_TOOL_CALL_ID=` prefixes. The count assertion reported `left: 4`, `right: 2`. Rerunning with `CODEX_TOOL_CALL_ID` unset cleared both uv failures. The boxed test passed in both configurations with the deprecated alias set explicitly to the empty string.

## Fix

Command-local workaround: `env -u CODEX_TOOL_CALL_ID CODESCOUT_EMBEDDER_URL= ./scripts/gate.sh --check`.

## Tests added

The existing assertions provide the reproduction. The uv half is fixed in `eff359f7b` (the recorder splits on `\nCALL`): with `CODEX_TOOL_CALL_ID=probe` the test failed before and passes after (checked on 2026-11-26). The boxed half is NOT reproduced: with `CODESCOUT_EMBEDDER_URL=http://127.0.0.1:1` set, `the_json_skeleton_view_carries_the_lines_in_one_object` passed without any change, so the warning came from another source of the embedding setting in that shell. A change that removed `CODESCOUT_EMBEDDER_URL` in the fixture was reverted for that reason.

## Resume

Isolate embedding settings in the box fixture and have the fake uv recorder identify call records by the `CALL ` line prefix.

## Fix provenance

- **SHA:** `eff359f7b17fe85ac7a98b136066ac896fdfa950` (`experiments`)
- **patch-id:** `87e125dbc96ca6e162754ac1129f8a0e9b4f61dd`
- **SHA:** `55859de73955b4a21ac7e188d59d01ce774ba8a8` (`experiments`)
- **patch-id:** `64c18d190f8c526bd676f05254f2b5ccc2eaa55a`

## Closed

The boxed JSON case was reproduced when the canonical CODESCOUT_EMBEDDING_URL was unset and CODESCOUT_EMBEDDER_URL=http://127.0.0.1:1 was set. The existing stderr assertion failed on the alias deprecation warning before the fixture cleared the URL aliases. It passed after the fix. Verified together with the existing uv recorder fix by running the full integration gate with the canonical URL unset, the deprecated URL present, and CODEX_TOOL_CALL_ID=box-regression. Both Rust configurations, formatting, Clippy, and the Python light lane exited 0. The final rebase carried only documentation changes whose paths and filenames have no references in src or tests.
