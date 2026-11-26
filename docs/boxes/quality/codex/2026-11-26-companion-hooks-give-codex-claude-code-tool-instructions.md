---
kind: entry
status: fixed-verified
title: Companion hooks give Codex Claude Code tool instructions
closed: 2026-11-26
created: 2026-11-26
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-11-26 inbox created codescout:anonymous'
- '2026-11-26 inbox -> fixed-verified codescout:anonymous'
severity: med
status_since: 2026-11-26
tool: codescout-companion hooks
---

## Observation

On 2026-11-26, Codex CLI 0.171.0 with codescout-companion 1.23.9 surfaced two Claude Code instructions in this repository. The SessionStart banner said to call `Skill('codescout-companion:reconnaissance')`. A PreToolUse rejection of `exec_command(cmd="cat CLAUDE.md")` correctly suggested codescout's `run_command`, then named `ToolSearch`, `/mcp` and the `! <command>` prompt as recovery steps. The active tool registry had codescout's MCP tools and exposed neither a `Skill` nor a `ToolSearch` callable.

## Evidence and recovery

The work proceeded through `functions.exec` using `ALL_TOOLS` to inspect schemas and `tools.mcp__codescout__workspace`, `run_command` and `read_file` to activate and read the repository. In a fresh local app-server process for the same working directory, `skills/list` returned 63 skill records with no load errors, including enabled `codescout-companion:reconnaissance`. `hooks/list` returned 37 hooks, all with `trustStatus=trusted`. Those two counts cover the returned app-server records for this working directory. The startup banner and the actual rejection establish execution only for the hooks observed in this turn.

Installed sources under `codescout-companion/1.23.9`: `hooks/session-start.mjs:234` emits the Skill instruction and `hooks/pre-tool-guard.mjs:75` documents the Claude-only footer emitted at lines 80–97. The similar Claude Code discovery issue remains in the general ledger: [[2026-11-21-the-session-start-hook-says-tools-load-automatically-no]].

## Bug

Tracked in [[claude-plugins/2026-11-26-codex-companion-hooks-suggest-unavailable-claude-code-tools]].

## Expected

The Codex hook text names the available tool resolution path and refers to installed skills using Codex's skill vocabulary. Verify both the startup banner and a real guarded shell call in a fresh Codex session.

## Closed

Released in codescout-companion 1.23.10 (release e81428f1c8; source fix 81919fb). Verified in a Codex session with 1.23.10: the startup banner points to codex mcp list, and the same guarded git status probe that previously denied execution with ToolSearch, /mcp, and ! <command> emitted Codex-specific advice and ran with exit 0.
