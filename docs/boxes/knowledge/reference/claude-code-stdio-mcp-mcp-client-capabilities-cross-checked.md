---
kind: entry
status: dropped
title: 'Claude Code → stdio MCP: MCP client capabilities (cross-checked, not all live-verified)'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- **Elicitation** (server→user structured prompt): supported since **v2.1.76**
  — confirmed by two independent sources; rmcp `elicitation` feature already
  enabled in `Cargo.toml` (`Cargo.toml` line 54, verified 2026-11-27). Tension with codescout's progressive-disclosure
  design; adopt only as a CC-gated layer over the existing compact disambiguation
  list, never the primary path.
- **Progress notifications**: ~v2.1.172. **Resources + `list_changed`**,
  **Prompts** as `/mcp__codescout__<name>` slash commands: supported.
  **`alwaysLoad`** MCP config bypasses tool-search deferral (recent).
- **Roots** (client advertises workspace roots): planned only, open issue #57243.
- **Sampling** (server→client LLM): NOT supported client-side.

**Part of:** [[claude-code-stdio-mcp-server-environment]]

## Closed

Archived 2026-12-14 at the operator's word. Captured at Claude Code 2.1.177; the client is 2.1.346 now, so nothing here is re-measured. The elicitation/roots/sampling facts are not used by any code or doc that is still read.
