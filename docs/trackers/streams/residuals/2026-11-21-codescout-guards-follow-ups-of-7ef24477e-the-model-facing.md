---
kind: entry
status: open
title: 'CODESCOUT_GUARDS follow-ups of 7ef24477e: the model-facing text still says cat and sed on source are blocked, and IL-3 (pipe_refusal) is not under the switch'
created: 2026-11-21
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
status_since: 2026-11-21
---

Reported by session 39db8aaf (stef) in the status sync of 2026-11-21, before the operator closed that session. The transcript stays resumable: `claude --resume 39db8aaf-3d15-457c-9dd6-580913e0380d` (profile ~/.claude-stef).

## Now

Three decisions wait for the operator. None is started.

1. Update the model-facing text in `src/prompts/mod.rs` and at `src/tools/run_command/mod.rs:371`, which still says that `cat` and `sed` on source are blocked. Under `CODESCOUT_GUARDS=permissive` (and unset means permissive) that is no longer true.
2. Move IL-3 (`pipe_refusal`) under the switch. Evidence for the cost of IL-3: 145 refused calls that the next call fixed, in the transcripts since 2026-11-18 (tally of session 150acfa9).
3. The switch takes effect only after an MCP restart (`/mcp`).

Not verified by the writer of this entry: the line number 371 and the claim about the default come from the peer's self-report.
