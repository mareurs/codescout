---
kind: bug
status: fixed
title: VS Code/Copilot background job end wake is not delivered
tags:
- cluster/unclassified
- copilot
- wake-hook
opened: 2026-11-18
closed: 2026-11-18
owner: marius
---
# BUG: VS Code/Copilot background job end wake is not delivered

## Summary
A codescout `run_command(run_in_background=true)` job can finish successfully, but this VS Code/Copilot session receives no end-wake hook notification. The job record and log are complete; the companion wake engine and its unit suite are otherwise green.

## Class fit
Host-integration compatibility bug: the companion wake script is Claude-host-shaped and exits before arming in a VS Code/Copilot process.

## Symptom (Effect)
After ending a turn with `@bg_00000016`, the job:

- started successfully;
- wrote `BG_HOOK_SMOKE_OK`;
- ended with exit 0 after about 3 seconds;
- had an exited JSON record at `/tmp/codescout-bg/4124730-463389ef-bg_00000016.json`;
- did not produce a wake message even after several minutes.

A later `tail -50 @bg_00000016` read confirmed `exited 0` and the log contained the expected marker.

## Reproduction
1. In this VS Code/Copilot session, run a codescout command with `run_in_background=true`.
2. End the turn when the tool says a wake may arrive.
3. Wait several minutes.
4. Observe no wake; read the `@bg_*` handle and confirm the record is `exited 0`.

Observed commit:

```text
git rev-parse HEAD
29b24cc4a0e0079e10392a6895902331691843c4
```

## Environment
- Host: VS Code GitHub Copilot Chat
- MCP server: codescout 0.15.0
- OS: Linux 7.2.15-zen1-1-zen x86_64
- Companion plugin: enabled and registered in VS Code settings
- Companion wake test: 62/62 passing
- This process exposes `VSCODE_PID` but not `CLAUDE_PROJECT_DIR`, `CLAUDE_CONFIG_DIR`, or `CODESCOUT_WAKE_ENVIRONMENT_ID`

## Root cause
The companion hook entry point in `../claude-plugins/codescout-companion/hooks/wake-on-job-end.mjs:252-256` begins with:

```js
if (!process.env.CLAUDE_PROJECT_DIR) process.exit(0);
```

The VS Code/Copilot process in this session did not provide `CLAUDE_PROJECT_DIR`. The engine therefore had no opportunity to parse the spawn response or create a watch artifact.

The record directory contains only the JSON record and no `.watch`, `.delivered`, or `.wake-owner.json` sidecars for the smoke job. This distinguishes an engine-execution failure from host wake/hook filtering but does not by itself prove whether VS Code invoked the hook.

## Evidence
- Job record state: `exited 0`, `finished_at` about 3 seconds after `started_at`.
- Job log: `BG_HOOK_SMOKE_OK`.
- `./hooks/wake-on-job-end.test.sh`: 65 pass, 0 fail after VS/Copilot map-only PostToolUse coverage.
- `./hooks/wake-vs-agent-stop.test.sh`: 6 pass, 0 fail for terminal, running→terminal, no-map and no-second-block cases.
- A live VS/Copilot run produced a terminal record and showed the AgentStop bridge is the next required verification surface.
- VS Code settings contain `chat.plugins.enabled: true` and the companion plugin location.

## Hypotheses tried
1. **Hypothesis:** the background process failed or never ran. **Test:** read the `@bg_*` handle and record. **Result:** it ran and exited 0.
2. **Hypothesis:** the record was not visible or lacked terminal state. **Test:** read the JSON record and log. **Result:** terminal state and marker were present.
3. **Hypothesis:** the wake engine implementation was broken. **Test:** run `wake-on-job-end.test.sh`. **Result:** 62/62 passed.
4. **Hypothesis:** VS Code/Copilot provides Claude environment variables. **Test:** inspect the current VS Code process environment. **Result:** `CLAUDE_PROJECT_DIR` and `CLAUDE_CONFIG_DIR` were absent.

## Fix
Implemented 2026-11-18. VS Code/Copilot `PostToolUse` now writes only the session-to-record map and does not run an in-band watcher. A new `Stop`/`agentStop` hook polls armed maps, claims terminal jobs once, and returns `decision: block` with the wake reason to force one continuation turn. Claude/Codex keep their native wake branches.

## Tests added
- `wake-on-job-end.test.sh`: VS/Copilot map-only behavior plus existing Claude wake paths.
- `wake-vs-agent-stop.test.sh`: terminal record, running→terminal poll, no-map, second-block prevention, and Claude/Codex skip.

## Workarounds
Until the reloaded VS window is live-tested, read `@bg_*` handles explicitly after starting a job.

## Resume
Reload the VS Code plugin/window so `hooks.json` loads `wake-vs-agent-stop.mjs`, then start a short background job and end the turn. Verify that `Stop` returns `decision:block` and the next model turn receives the terminal job reason without any intervening tool call.

## References
- `/home/marius/work/claude/claude-plugins/codescout-companion/hooks/wake-on-job-end.mjs`
- `/home/marius/work/claude/claude-plugins/codescout-companion/hooks/wake-on-job-end.test.sh`
- `/home/marius/work/claude/claude-plugins/codescout-companion/README.md`
- `/tmp/codescout-bg/4124730-463389ef-bg_00000016.json`
