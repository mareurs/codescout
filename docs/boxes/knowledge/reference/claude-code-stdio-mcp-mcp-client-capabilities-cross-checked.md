---
kind: entry
status: in-force
title: 'Claude Code → stdio MCP: MCP client capabilities (cross-checked, not all live-verified)'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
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
