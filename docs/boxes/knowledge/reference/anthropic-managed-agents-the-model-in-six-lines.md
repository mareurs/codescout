---
kind: entry
status: in-force
title: 'Anthropic "Managed Agents": The model, in six lines'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

1. **Session** = an append-only log of everything that happened. It is durable and lives outside the harness and the sandbox.
2. **Harness** = the loop that calls Claude and routes tool calls. **Brain** = Claude plus its harness. It is stateless and replaceable.
3. **Hands** = sandboxes and tools. Each one is called through one shape: `execute(name, input) -> string`. The harness does not know whether a hand is a container, a phone or an emulator.
4. Recovery: a dead container is a tool error that Claude may retry (a new one is provisioned: "the container became cattle"). A dead harness restarts with `wake(sessionId)`, reads the log with `getSession(id)` and continues from the last event.
5. Context: compaction, trimming and memory files are all irreversible choices about what to keep. The session keeps everything and answers positional reads (`getEvents()`: resume, rewind, reread). The harness decides what enters the window. "The session guarantees only durability and availability for querying"; context management stays in the harness.
6. Security: credentials must never be reachable from the sandbox where generated code runs. Two patterns: vault-wired auth at provision time (Git clone token), and an MCP proxy that swaps a session token for the real credential. Narrow token scoping was rejected as the main defence, because it assumes the model stays weak.

Stated design principles: stable interfaces over implementations ("opinionated about the shape of these interfaces, not about what runs behind them"); components are cattle, not pets; do not encode assumptions about model weakness, because they expire (the Sonnet 4.5 "context anxiety" reset became dead weight on Opus 4.5); enforce security structurally.

**Part of:** [[anthropic-managed-agents-brain-hands-session-reference-for]]
