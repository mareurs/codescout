# A-105 — A subagent cannot run any shell command in auto mode: Bash is routed away, and `run_command` is refused after the hook rewrites its input

- **Kind:** bug
- **Severity:** high (work blocked: a subagent has no working shell path)
- **Surface:** codescout-companion PreToolUse hooks + `run_command`, Claude Code auto mode, subagent
- **Date:** 2026-11-16
- **Build:** afac1bb72

**Did:** From the main session (auto mode), launched one general-purpose subagent whose only
task was to run `echo ok`. The brief told it to fall back to `run_command` if Bash was blocked.

**Expected:** `ok`, exit 0, through either Bash or `run_command`.

**Got (as reported by the subagent):**
- Bash: blocked by a PreToolUse hook: "This call is blocked because codescout offers a leaner
  path for shell work."
- `run_command(command="echo ok", effect="read")`: refused by auto mode twice, same message
  both times: "The server-side auto mode classifier gave no verdict", because a hook changed the
  call's input after review. The added field was `dev.codescout.mcp/agentId` (the companion's
  per-subagent caller stamp).
- The subagent stopped after the second refusal. Net result: no shell at all for that subagent.
  In the same session, `run_command` from the main agent (no agentId stamp) worked normally.

**Repro:** 1/1. Auto mode, codescout-companion installed, spawn any subagent, ask it to run a
trivial command.

**Evidence:** subagent hand-back report (in session); not copied to raw/ yet.

**Cost:** the delegated task fails completely; the agent is told to stop and the user is told to
disable a hook or leave auto mode, which removes either the routing or the safety layer.

**Known?** Not found in the codescout repo's docs/issues in a quick search. A private project's
notes record an earlier, possibly related report (2026-11-12): "PreToolUse hook returned
updatedInput without permissionDecision:allow" during a subagent run, cause unknown. Not proven
to be the same defect.

**Idea:** The Bash route and the agentId stamp together close every shell path for subagents in
auto mode. Either stamp the caller identity without rewriting the tool input (so the classifier's
verdict still applies), or have the stamping hook return an explicit allow decision consistent
with the reviewed input, or skip the Bash block when the recommended alternative is known to be
refused for that caller.

**Status:** fixed (2026-11-17)

**Resolution:** sent to the maintainer 2026-11-17. Fixed upstream in claude-plugins `d32c1f6`
("fix(hooks): principal-stamp stamps nothing in auto mode"), released as codescout-companion
1.22.3. In auto mode the stamping hook now leaves the tool input unchanged, so the classifier's
review stands. Trade-off accepted upstream: in auto mode a subagent shares its parent's guide
ledger again.

**Verified:** 2026-11-17, Claude Code 2.1.326, companion 1.22.3, auto mode. A subagent asked to
run `echo ok`: Bash blocked (expected routing), `run_command` succeeded on the first call with
`ok`, no `agentId` rewrite reported. Note: the first test after `/reload-plugins` still showed the
old behaviour (one refusal, then success on the quoted-input retry). It passed after a second
`/reload-plugins`, so a reload may not swap running hooks right away.
