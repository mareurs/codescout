---
kind: entry
status: fixed-verified
title: Reconnaissance chooses a foreign statusline session in Codex
closed: 2026-11-26
created: 2026-11-26
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-11-26 inbox created codescout:anonymous'
- '2026-11-26 inbox -> fixed-verified codescout:anonymous'
severity: low
status_since: 2026-11-26
tool: codescout-companion:reconnaissance
---

## Observation

On 2026-11-26, the installed codescout-companion 1.23.9 `skills/reconnaissance/SKILL.md:55` recommends touching `.buddy/$SID/recon-active`. The identity expression at line 58 reads `CLAUDE_CODE_SESSION_ID` and falls back to `.buddy/.current_session_id`. It never reads `CODEX_SESSION_ID`.

## Reproduction and impact

From the live Codex 0.171.0 session, run the identity selection through codescout's `run_command` and compare the candidate with the native Codex session ID. The command environment exposed `CODEX_SESSION_ID` and `CODEX_THREAD_ID` and lacked `CLAUDE_CODE_SESSION_ID`. The fallback file contained a value that differed from the current Codex session ID, so the documented command would have placed the marker under a different session. The probe compared values without printing them and skipped the marker write. The Codex-side statusline effect remains unverified.

## Bug

Tracked in [[claude-plugins/2026-11-26-reconnaissance-statusline-guidance-selects-a-different]].

## Follow-up

The installed skill exports a separate counter writer with the same lookup. Calling only `_session_id` from the source `codescout-companion/skills/reconnaissance/recon_count.py:28` in the live Codex command environment returned the marker candidate, which differed from the native Codex session ID. The probe did not write a counter. Both marker and counter resolve through the shared last-writer file in this session. Buddy’s statusline reads both under its own session directory at `buddy/scripts/statusline.py:362`.

## Expected

Use the current harness's session identity when a marker consumer supports it. Otherwise omit the marker step for that harness.

## Closed

Released in codescout-companion 1.23.10 (release e81428f1c8; source fix ef35b93). Ran the installed recon_count.py against a fixture with a foreign last-writer pointer. Neither CODEX_SESSION_ID nor CODEX_THREAD_ID caused a write. The Claude Code control wrote a counter under its own session. The installed skill matches the tested source; all 12 recon-count checks passed, including the marker snippet and Claude Code control.
