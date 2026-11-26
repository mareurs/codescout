---
kind: entry
status: inbox
title: Codex journals a tool callback before its cell start
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:anonymous'
severity: med
status_since: 2026-11-26
tool: native_execution_provenance
---

## Observation

Owner: Codex experimental native execution provenance producer. Verified with Codex source commit 019180abbbf15aef36a7c2f0293bf1f9f228c3e9 and Codescout 483e0d22b in a disposable Codex profile against a local scripted Responses API. The profile used real Codex Code Mode execution, the Codescout MCP server, and a private coordination directory.

## Reproduction

1. Start a real `codex exec` thread. Use Code Mode to activate the project, read the Codescout guide and project memory, locate a symbol, read its file, then write deliberately unformatted Rust via `edit_file`.
2. Cold-resume that thread in a second Codex process and invoke foreground `codescout fmt-mine --check-and-apply` through `run_command` with explicit `effect: write`. The disposable profile explicitly allows `memory`; each of the six pre-formatter MCP calls completes without an item error.
3. Read the producer journals in sequence order. In the approved reproduction, `mcp__codescoutsymbols` has its `cell_callback` at record 52 and the matching `cell_start` at 53 in the resume epoch. A separate reproduction also recorded a `get_guide` callback ahead of its start.

Codescout reports `native execution checkpoint refused: unsupported or late cell callback`, exits 1, and preserves the exact unformatted input bytes. The format refusal reproduces after all pre-formatter MCP operations succeed, so generic tool approval is independent of this issue. Basic single-process MCP discovery followed by an edit and formatting passed in separate live controls.

## Source and expected contract

In the Codex producer, `codex-rs/core/src/tools/code_mode/execute_handler.rs` awaits `code_mode_service.execute` before calling `ExecutedToolCalls::start_cell` and opening the core dispatch gate. `CodeModeCellDelegate::provenance_tool_received` in `codex-rs/core/src/tools/code_mode/delegate.rs` records wire admission immediately. The transport can admit the callback before core records its wrapper binding. The dispatch gate orders tool execution, while the raw callback journal record is emitted upstream of it.

Record each cell's binding to the wrapper before journaling that cell's first callback or closing event. Exercise an early callback in a regression that verifies producer order and successful certification across cold resume. Preserve fail-closed behavior for genuinely missing, duplicate, or late events.

## Related

- [[2026-11-26-codex-code-mode-writes-stay-unknown-after-cold-resume]]
- [[2026-11-26-a-failed-output-buffer-lookup-blocks-native-codex-formatting]] is a separate Codescout-owned refusal involving the shared uncertainty marker.
