---
kind: entry
status: in-force
title: 'Hint channel slices 1-2: Measured facts the hook rests on (Claude Code 2.1.318 and 2.1.311, claude-haiku-5-5, n = 1 per mode per version; see codescout-companion/contracts/fixtures/cs-verified/results.md)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 edited:title codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- `tool_response` is a list of blocks; empty stdout is accepted; `exit 2` leaks stderr and the full command line to the model (never use it); a timeout cancels and leaves the result unchanged; the relocated text reaches the model as a system-role message `PostToolUse:<tool> hook additional context: ...`, not a system-reminder tag.
- Host gate: hook stdin `session_id` equals the `CLAUDE_CODE_SESSION_ID` the CLI sets for the hook (it overwrites an inherited value), in -p, resume, fork, interactive across `/clear`, subagent. Silent fail-closed in unmeasured modes is the risk.
- A `--settings` hook whose command contains `${CLAUDE_PLUGIN_ROOT}` is refused by the CLI: the shipped entry runs only as a plugin hook.
- The hook refuses advice text with invisible or non-printing characters (Unicode Cc, Cf, Co, Cn, Cs, Zl, Zp, Default_Ignorable, U+2800, Zs except space, 9+ combining marks), a `[cs-` or `system-reminder` marker after NFKC, anything over 1000 code points, and requires a `mcp__codescout__` tool-name prefix.

**Part of:** [[harness-delivered-hints-slices-1-and-2-state-and-resume]]
