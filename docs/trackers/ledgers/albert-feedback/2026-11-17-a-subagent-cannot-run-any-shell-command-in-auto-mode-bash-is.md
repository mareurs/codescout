---
kind: entry
status: fixed
title: 'A subagent cannot run any shell command in auto mode: Bash is routed away, and run_command is refused after the hook rewrites its input'
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 fixed created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: high
status_since: 2026-11-17
surface: companion PreToolUse hooks and run_command (subagent, auto mode)
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-105, reported 2026-11-16. Albert marked it fixed and re-verified on 2026-11-17. The fix is in the claude-plugins repository (the companion), not in codescout.

**Did:** From the main session (auto mode), launched one general-purpose subagent whose only task was to run `echo ok`. The brief told it to fall back to `run_command` if Bash was blocked.

**Expected:** `ok`, exit 0, through either Bash or `run_command`.

**Got (as the subagent reported):**

- Bash: blocked by a PreToolUse hook: "This call is blocked because codescout offers a leaner path for shell work."
- `run_command(command="echo ok", effect="read")`: refused by auto mode twice with the same message: "The server-side auto mode classifier gave no verdict", because a hook changed the call's input after review. The added field was `dev.codescout.mcp/agentId` (the companion's per-subagent caller stamp).
- The subagent stopped after the second refusal. Net result: no shell at all for that subagent. In the same session, `run_command` from the main agent (no agentId stamp) worked.

**Repro:** 1/1. Auto mode, codescout-companion installed, spawn any subagent, ask it to run a trivial command.

**Cost:** The delegated task fails completely. The user is told to disable a hook or leave auto mode, which removes either the routing or the safety layer.

**Known?** Not in the codescout repository's `docs/issues/` at the time. Albert's private notes record an earlier, possibly related report (2026-11-12): "PreToolUse hook returned updatedInput without permissionDecision:allow" during a subagent run, cause unknown. Not proven to be the same defect.

**Fixed:** Albert's resolution, 2026-11-17: fixed upstream in claude-plugins `d32c1f6` ("fix(hooks): principal-stamp stamps nothing in auto mode"), released as codescout-companion 1.22.3. In auto mode the stamping hook now leaves the tool input unchanged, so the classifier's review stands. Trade-off accepted upstream: in auto mode a subagent shares its parent's guide ledger again.

**Verified (by Albert):** 2026-11-17, Claude Code 2.1.326, companion 1.22.3, auto mode. A subagent asked to run `echo ok`: Bash blocked (expected routing), `run_command` succeeded on the first call, no `agentId` rewrite reported. The first test after `/reload-plugins` still showed the old behaviour (one refusal, then success on the quoted-input retry). It passed after a second `/reload-plugins`, so a reload may not swap running hooks right away. The smoke test report (2026-11-17) repeats the check: `run_command` worked in both general-purpose subagents.

**Idea (Albert, applied upstream):** Stamp the caller identity without rewriting the tool input, so the classifier's verdict still applies.
