---
kind: entry
status: in-force
title: 'Which hook output field: Result (same in both harnesses)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

| Hook stdout | Model sees it | User-facing channel |
|---|---|---|
| A: `additionalContext` only | yes | CC: only the raw `hook_response` event (needs `--include-hook-events`). Codex: `hook/completed` entry kind `context`. |
| B: `additionalContext` + `systemMessage` | the context only, not the message | CC: `system/informational` "PostToolUse:Bash says: <text>", level notice. Codex: entries `warning` + `context`. |
| C: `systemMessage` only | no | CC: informational notice. Codex: entry `warning`. |
| D: plain stdout | no | nothing user-facing in either |
| E: stderr, exit 0 | no | nothing user-facing in either |

Model-side proof: CC, the model answered `ARM-A: PROBE-A context`, `ARM-B: PROBE-B context`, `NONE` for C, D, E. Codex, the rollout holds developer messages `PROBE-A context` and `PROBE-B context` (kind `hooks.additional_context`) and nothing for C, D, E; the Codex model declined to quote its notes, so its own report was not used.
Codex hook output entry kinds in the app-server schema: `warning`, `stop`, `feedback`, `context`, `error`.

**Part of:** [[which-hook-output-field-reaches-the-model-and-which-reaches]]
