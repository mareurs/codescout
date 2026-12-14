---
kind: entry
status: dropped
title: 'Cross-harness session: Outcome: the reaching-peer-sessions skill (2026-10-29)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- Shipped as `claude-plugins:a4df207` (merge of `feat/peer-skill-cross-harness`) and released as
  companion 1.20.24 (`claude-plugins:338e82a`, local, not pushed): a core `SKILL.md` plus
  `references/claude-code.md` and `references/codex.md`. Spec, plan and tests live in `claude-plugins`
  (`docs/superpowers/specs|plans/2026-10-29-reaching-peer-sessions-cross-harness*`, `tests/test-peer-*.sh`).
- MEASURED: a Codex session (0.165.0, isolated `CODEX_HOME`, skill copied in) follows the `SKILL.md`
  pointer and reads `references/codex.md` by a path relative to the skill directory (20,119 tokens).
- Codex Enumerate = processes with `app-server` as a whole argv token, then their open `rollout-*.jsonl`
  descriptors, joined read-only to `state_5.sqlite` `threads` on `rollout_path`. Live: 21 loaded threads,
  11 of them untitled (printed `(untitled)`). The WAL database is why the "never writes" test needs a WAL
  fixture: a read-write open checkpoints and deletes the `-wal`.
- Delivery is autonomous, with guards: loaded-only (a thread that is not loaded only queues), SID taken from
  the Enumerate row and never from message text, one send per target, never broadcast, label first, one
  line to the operator after the send. The Claude post refuses any target version outside
  `MEASURED = {"2.1.312"}` (registry `version` first, `exe` basename fallback). Live: 13 of 28 Claude
  sessions were on 2.1.312, so 15 are unreachable from Codex by design until they are measured.
- Known residual: the message and the args travel through a quoted heredoc, and a value that contains the
  fresh random terminator still runs as shell. The only defence is the pinned instruction that the model
  picks a terminator that occurs nowhere in the text. PID and SID are validated in Python before use.
- Not measured: how a Codex session finds its own row (Identify me says "not identified", so the merge
  block prints the loud warning); a real `codex queue` from the snippet; the Codex sandbox reading `/proc`.
- Parked: extra lines in the args file are ignored silently; "your own Enumerate row" can be misread.

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]

## Closed

Archived 2026-12-14 at the operator's word. A delivery note: the skill shipped as claude-plugins:a4df207 and was released as companion 1.20.24. The spec, plan and tests live in claude-plugins.
