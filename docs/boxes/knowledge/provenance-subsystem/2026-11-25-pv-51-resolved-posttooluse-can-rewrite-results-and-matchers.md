---
kind: entry
status: settled
title: 'PV-51: RESOLVED — PostToolUse CAN rewrite results and matchers reach third-party MCP; the dominant term is ours'
closed: 2026-11-25
created: 2026-11-25
entry_kind: gap
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-51]]
**Type:** gap
**Status:** settled
**Priority:** high
**Title:** RESOLVED — PostToolUse CAN rewrite results and matchers reach third-party MCP; the dominant term is ours
**Detail:** Resolved by a Claude Code hook-documentation check performed in the design-review session (NOT independently verified in this repo — no local copy of the hook schema was available, and the companion contains no precedent). Both halves are supported: (1) PostToolUse returns `hookSpecificOutput.updatedToolOutput` which REPLACES the tool's original result (`additionalContext` is the additive field; a top-level `{decision:"block"}` suppresses visibility entirely, the tool having already run). (2) Matchers accept regex over MCP tool names, so `mcp__.*` catches every third-party MCP result. Two design constraints: hook output strings cap at 10,000 characters, beyond which content spills to a file and a preview+path is returned — an overflow behaviour that IS a buffer and suits the use case; and PostToolBatch explicitly cannot modify individual tool outputs, so bounding is per-call by construction. ARCHITECTURE, using machinery that already exists on both sides: a PostToolUse hook matching `mcp__.*` writes the full payload into codescout's existing @tool_* output buffer and returns a summary plus handle via updatedToolOutput. Retrieval stays available; inline cost collapses. That is [[provenance-subsystem-recovered-entries:PV-43]]'s policy applied at the layer that can actually enforce it.
**Evidence:** Claude Code hook docs (design-review session); codescout-companion/hooks/hooks.json
**Gated on:** -
