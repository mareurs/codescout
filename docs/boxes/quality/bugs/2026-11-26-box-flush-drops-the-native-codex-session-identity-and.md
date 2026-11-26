---
kind: entry
status: fixed
title: Box flush drops the native Codex session identity and refuses the caller
anchors:
- src/cli/boxes/core.rs sha256:b9b6a688f822be2c2d8a82b6bc60777aa06aa0417451824e0cf6d0d672df50ee
- src/cli/boxes/flush.rs sha256:c267efa8cf89f9c92a62e4e25eb645a390c6cfe85b47316229396b83aa95aec5
closed: 2026-11-26
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-26 open -> fixed codescout:3cd6fb7f-6114-4f00-ab36-14fac1c335e4'
severity: medium
status_since: 2026-11-26
---

## Summary

An explicit `codescout box flush` from a native Codex session refuses before it can attempt a session flush, even with `CODEX_SESSION_ID` present. Its refusal directs the caller to switch to Claude Code. The repository's harness-neutral context and commit hooks already recognize `CODEX_SESSION_ID` as a native root.

## Symptom

```text
NOT DONE — flush needs a session id; CLAUDE_CODE_SESSION_ID is not set, so run it inside a Claude Code session
```

## Reproduction

From a native Codex session in the main checkout, observe that `CODEX_SESSION_ID` is set and `CLAUDE_CODE_SESSION_ID` is unset, then run `codescout box flush`. The observed command returned 2. The reproduction used the current installed binary during the Nov 26 usage investigation. Source checked at a9b9f7b35ad96248029aba0d61ce6a0523e0117e.

## Root cause

`Session::from_env` in `src/cli/boxes/core.rs` reads `CLAUDE_CODE_SESSION_ID` as its only identity source. `flush_run_at` in `src/cli/boxes/flush.rs` passes `session.id` to `flush_command`, and `session_for` refuses the missing identity with a Claude-only remedy. [Harness-neutral session context](../../../conventions/harness-neutral-session-context.md) describes the two native root identities and the commit guards which accept them.

## Evidence

`.codescout/usage.db`, `tool_calls` row `465344` at `2026-11-26 08:26:50.513` UTC, records `call:box`, `outcome=error`, `command_exit=2`, and the refusal above. The shell environment check showed `CODEX_SESSION_ID` and `CODEX_THREAD_ID` present, with `CLAUDE_CODE_SESSION_ID` and `CODESCOUT_CONTEXT_FILE` absent. During filing I committed the one path printed by `admit` using its explicit Git command.

## Fix

Open. Establish the same trusted root identity for batch recording and flushing, and preserve the existing equality check for a supplied `--session` value. Give guidance appropriate to the resolved harness or to a genuinely missing identity.

## Tests added

Live CLI reproduction recorded above. A regression test belongs with the fix.

## Resume

Check the recording and flushing paths together with native Codex and Claude roots, a missing identity, and an explicit flag naming a different owner.

## Closed

Fixed in 16704e431 (patch-id 7bdd12c9027d4f962ad734909926dac607f1f65f): `Session::from_env` in `src/cli/boxes/core.rs` now reads `CODEX_SESSION_ID` beside `CLAUDE_CODE_SESSION_ID` (two simultaneous roots give no owner), and `session_for` in `src/cli/boxes/flush.rs` names both variables in its refusal. Verified 2026-11-26 on HEAD: `regression_box_flush_uses_the_native_codex_root_for_a_batched_write` and `regression_box_flush_refuses_ambiguous_native_roots` pass (`cargo nextest run --test cli_box -E 'test(regression_box_flush)'`: 2 passed). Not re-run live from a native Codex session.
