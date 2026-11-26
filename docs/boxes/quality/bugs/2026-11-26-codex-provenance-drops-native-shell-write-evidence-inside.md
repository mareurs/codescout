---
kind: entry
status: fixed
title: Codex provenance drops native shell write evidence inside code mode
anchors:
- bundled/codex_history.py#read_codex_history sha256:b037c1a97de9c1d596ed0dd8f5125030dca384d6cfb9cd0e6530ff9cd59f1374
closed: 2026-11-26
created: 2026-11-26
entry_kind: bug
last_observed: 2026-11-26
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-26 open -> landed codescout:anonymous'
- '2026-11-26 landed -> fixed codescout:anonymous'
severity: medium
status_since: 2026-11-26
---

## Summary

Stock Codex 0.172.0 persists a native `CommandExecution` item for a successful shell write inside `functions.exec`. The provenance reader adds a generic unsupported-item gap and leaves the shell writer unattributed even when the record has the actual command, working directory, root/thread context and exit status. In the same cell, the reader correctly recovers the Codescout MCP writer.

## Symptom

The replay returned `UNKNOWN` for both files. For `probe.md`, it also reported “written by THIS session.” For `shadow.md`, it reported “no record of any session writing this path in the window,” despite the verified change to the file.

## Reproduction

In a disposable Git checkout with both files tracked, run stock Codex 0.172.0 with code mode. In one cell, call the Codescout MCP `edit_file` on `probe.md`, and run `exec_command` with `printf '%s\\n' 'changed via nested shell' > shadow.md` in the Git checkout. Verify both files changed and run `bundled/file-provenance.py` against the profile's native history. Cold resume the same thread with a read-only turn and repeat.

The test used the real installed CLI, a local scripted Responses endpoint, and an isolated Codex profile. Both writes were reflected in tracked file bytes.

## Root cause

`bundled/codex_history.py` treats a paginated `event_msg/item_completed` with item type `CommandExecution` as unsupported. The shell action in this trace had no separate response-level `exec_command` request, because the JavaScript `exec` cell made the call. The existing response-level shell reader therefore never recovered the writer from this history.

## Evidence

The native completion stored `command = ["/usr/bin/bash", "-lc", "... > shadow.md"]`, a `file://` working-directory URI, `source = "unified_exec_startup"`, `status = "completed"`, `exit_code = 0`, and native thread and turn IDs. The bytes of `shadow.md` matched the expected marker. The same resume preserved the MCP writer and the missing shell attribution.

Recovery of this observed shell writer is distinct from certifying complete execution for the enclosing `functions.exec` cell. The latter still needs a native checkpoint and a participating ownership fence. See [[2026-11-26-codex-code-mode-writes-stay-unknown-after-cold-resume]].

## Direct shell comparison

A second live Codex 0.172.0 probe called `exec_command` directly and wrote a relative path from a working directory with a space. Both the response `function_call.call_id` and native `CommandExecution.id` were `call_probe_write`. The completed record represented the working directory as a `file://` URI ending in `/nested%20folder`. The response-level reader attributed the file to the correct root before and after resume, but `CommandExecution` independently added the unsupported-item gap, so the verdict stayed `UNKNOWN` in both checks. The shell digest therefore has two behaviors to verify: use the matching IDs to reconcile the direct duplicate, and recover the observed nested writer when only the native item exists.

## Fix

Read supported unified-exec Bash completions as shell operations using the actual argv, the local file URI for the working directory, the validated thread and turn, and the terminal exit status. When a native completion and a direct `exec_command` request agree on the call ID, command, working directory and available turn, reconcile them as a single operation. Conflicts and unpaired native completions retain coverage gaps. A failed shell execution can still provide evidence of a possible write.

## Tests added

The regression tests cover the native completion envelope, percent-encoded working directories, direct-call reconciliation, ambiguity, failed invocations, and nested shell writes inside an opaque wrapper. The targeted history, provenance, formatter, and native-policy suites passed (153 tests and 13 subtests).

## Resume

Stock Codex 0.172.0 reported `MINE` for a directly executed shell write in a directory with spaces, before and after cold resume. A separate live replay verified that `fmt-mine` formatted the tracked Rust file after resume. The mixed MCP and shell wrapper replay attributed both tracked files to the session before and after resume. The wrapper kept both verdicts `UNKNOWN` because its coverage was incomplete. These replays used disposable checkouts and an isolated Codex profile.

## Fix provenance

- **SHA:** `2962e065550fb9f6d81868bfa3dea4a50753c91b` (`experiments`)
- **patch-id:** `6507de71a09ba6179125f7a8654754f82273aacb`

## Closed

The native shell operation is reconciled with direct shell history and attributed inside mixed code mode. Verified with stock Codex 0.172.0 before and after cold resume, with the live formatter, and with targeted regression tests. The separate opaque-wrapper coverage issue remains tracked.
