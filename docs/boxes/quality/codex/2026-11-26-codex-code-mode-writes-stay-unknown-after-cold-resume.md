---
kind: entry
status: inbox
title: Codex code-mode writes stay UNKNOWN after cold resume
created: 2026-11-26
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-11-26 inbox created codescout:anonymous'
severity: med
status_since: 2026-11-26
tool: file-provenance.py
---

## Observation

In stock Codex 0.172.0 on 2026-11-26, a real `functions.exec` turn called `codescout edit_file` and changed one tracked Markdown fixture in a disposable Git checkout. The local Responses endpoint scripted the tool calls. Codex and Codescout executed them normally. Before resume, provenance found the writer for the same native root but returned `UNKNOWN` (exit 1) with `opaque Codex custom-tool wrapper; inner execution is not recoverable`.

## Recovery and impact

`codex exec resume` reopened the original thread in a new CLI process. An MCP read in the resumed turn reported the original native `CODEX_SESSION_ID`. Provenance still named the original writer and returned `UNKNOWN`; resume did not lose the recorded write or make the enclosing execution inventory complete. The normal ownership gate treats that verdict conservatively.

A direct MCP comparison hit a separate gap for namespace `mcp__codescout`. Replaying copies of both transcripts with the relevant function call/result representations omitted, while retaining the native successful MCP completions, yielded `MINE` for both. The real transcripts were unchanged. The opaque wrapper limitation is described in [the provenance conventions](../../../conventions/harness-neutral-session-context.md); the direct-call failure is tracked in [[2026-11-26-codex-provenance-marks-direct-namespaced-codescout-mcp]].

## Mixed-tool follow-up

A stock Codex 0.172.0 cell wrote separate tracked files through Codescout MCP and through `exec_command`. Both writes changed the expected bytes. The native history had a completed MCP item and a completed `CommandExecution` item. The reader recovered only the MCP writer and retained the wrapper gap before and after cold resume. The shell event includes the actual command and its working-directory URI. A direct shell control matched the response call ID with the native completion ID, including a percent-encoded working directory. See [[2026-11-26-codex-provenance-drops-native-shell-write-evidence-inside]].

The installed stock CLI rejected `native_execution_provenance` as an unknown feature. Enabling `executed_tool_call_metadata` in a separate disposable profile did not surface matching checkpoint or execution-inventory field names in the scripted endpoint's captured requests. Both file verdicts stayed `UNKNOWN`. These are local replay observations. The versioned native producer and ownership fence are a separate path in the experimental Codex source, not enabled in the stock CLI probe.

## Expected

Report recovered authorship separately from completeness, and preserve both across resume. A positive ownership verdict for code mode requires a supported complete execution history.
