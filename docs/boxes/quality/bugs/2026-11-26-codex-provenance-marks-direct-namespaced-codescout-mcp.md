---
kind: entry
status: open
title: Codex provenance marks direct namespaced Codescout MCP writes unknown
anchors:
- bundled/codex_history.py#_decode_call sha256:89d82a89db10f5942ad533a09cbc2b90a769dc7fff2b2917c80d59f082ad13bd
created: 2026-11-26
entry_kind: bug
last_observed: 2026-11-26
log:
- '2026-11-26 open created codescout:anonymous'
severity: medium
status_since: 2026-11-26
---

## Summary

A direct Namespaced MCP call to Codescout in stock Codex 0.172.0 writes successfully and is attributed to the correct session. The provenance classifier nevertheless returns `UNKNOWN` because it rejects the namespace on Codex's recorded function call. Cold resume preserves both the recovered writer and the false coverage gap.

## Symptom

Before resume, `python3 bundled/file-provenance.py probe.md` exited 1:

```text
UNKNOWN   probe.md
          coverage gap: "unsupported Codex tool namespace"
          written by THIS session (codex:01a218b7)
```

After resume, it again exited 1 with the same writer and coverage-gap reason. The second turn issued a read-only Codescout shell call, so the reason was reported for two direct calls.

## Reproduction

1. Start stock Codex 0.172.0 in a disposable Git checkout and profile with the local Codescout MCP server, using direct MCP mode.
2. Call `edit_file` to replace a marker in a tracked Markdown file. Verify the bytes changed and the native `event_msg/item_completed` records the successful `McpToolCall` for this thread.
3. Run `bundled/file-provenance.py` in the checkout with `CODEX_SESSION_ID` set to that thread ID, `FILE_PROVENANCE_CODEX_ROOTS_JSON` scoped to the profile's sessions, and an empty Claude history root.
4. Cold resume the same Codex thread and perform a read-only call. Repeat provenance.

The instrument was a real `codex exec --json` followed by `codex exec resume --json`, with a scripted Responses endpoint bound to loopback and a single Markdown fixture. Source revision at investigation was `4067d3002145d66221c784ab448102261afd6517`.

## Root cause

`bundled/codex_history.py:112` rejects any nonempty namespace other than `functions` before it recognizes legacy fully qualified Codescout tool names. The live direct call is stored as `namespace: "mcp__codescout", name: "edit_file"`. Its separate successful native MCP completion is recovered, but does not remove the gap from the function call representation.

## Evidence

A copy of the actual native transcript with only the two direct function call/result pairs omitted retained both successful native MCP completions and changed the verdict to `MINE` (exit 0). Original history and fixture bytes were untouched by the replay. A separate real code-mode run also preserved the writer after cold resume, with `UNKNOWN` for the separately documented opaque wrapper. The direct namespace issue does not depend on `functions.exec`.

## Fix

Pending.

## Tests added

None for this investigation. A regression fixture should exercise the exact native namespace plus member name and its matching completion before and after resume, with unknown namespace or unmatched call as conservative controls.

## Resume

Make the direct namespaced representation reconcile with the supported native MCP completion. Keep refusal for an unknown tool, malformed arguments, conflicting or missing result, and genuinely opaque wrappers.
