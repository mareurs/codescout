---
kind: entry
status: in-force
title: 'Which hook output field: Limits'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- One model per harness (CC haiku, Codex default), one PostToolUse/Bash shape, one run per arm. n=1: this shows the channel mapping, not its stability.
- Whether the interactive TUIs render a `context` entry or an `informational` notice was NOT looked at; only the event streams were.
- Plain `exec --json` in Codex shows no hook entries; use app-server.
- PreToolUse `additionalContext` was not probed here. Codex rollouts hold 99 developer messages `[cs-hint] Use read_file or find_symbol — Bash on source`, which suggests it works there; not checked per event.

**Part of:** [[which-hook-output-field-reaches-the-model-and-which-reaches]]
