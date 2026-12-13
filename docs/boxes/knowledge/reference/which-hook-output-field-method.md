---
kind: entry
status: in-force
title: 'Which hook output field: Method'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

One throwaway hook (`emit.py`, not kept) on PostToolUse/Bash. It picks an output shape from the command text (`echo ARM-A` .. `ARM-E`). One turn, five commands, per harness. Claude Code 2.1.318: `claude -p --model haiku --setting-sources project --settings <hooks> --output-format stream-json --verbose --include-hook-events`. Codex 0.167.0: own `codex app-server` over stdio, isolated `CODEX_HOME` (auth.json symlink, own hooks.json, trusted_hash copied from `hooks/list` `currentHash` into the isolated config.toml), read-only sandbox. The user's real config and session history were not touched.

**Part of:** [[which-hook-output-field-reaches-the-model-and-which-reaches]]
