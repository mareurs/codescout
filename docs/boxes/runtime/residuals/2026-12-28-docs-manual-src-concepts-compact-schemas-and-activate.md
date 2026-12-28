---
kind: entry
status: done
title: docs/manual/src/concepts/compact-schemas-and-activate-project-safety.md says a subagent's activate moves its parent
closed: 2026-12-28
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
- '2026-12-28 open -> done codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
status_since: 2026-12-28
---

The paragraph "Subagents are especially risky" and the section on per-request pinning describe the state before 2026-12-02. Since then a subagent's activate moves only that subagent (Claude Code with the plugin, OpenCode); it still holds for Codex and clients without identity. Not caused by this session's change; the page needs a rewrite of both parts, not one line.

**Promoted from:** scratch box of session ad5e0942-a8e5-49f6-b478-80972e2b1e72, entry 2026-12-27-docs-manual-src-concepts-compact-schemas-and-activate

## Closed

Rewritten from the code: which project a call uses, what a subagent's activate moves per client, the three warnings.
