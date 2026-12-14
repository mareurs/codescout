---
kind: entry
status: open
title: A plan step locks the exact paths a later write may touch, and writes without its token are refused
codescout: partial
created: 2026-12-13
entry_kind: pattern
layer: contract
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 edited:codescout codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/DesignSync
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** "`finalize_plan` — lock the exact set of paths you will write and delete … Returns a `planId`." "Calling write, delete, register, or unregister without a valid planId, or with paths outside the plan, is rejected." "Required ordering: list/read → finalize_plan → write/delete."

**Pattern:** a capability token from a reviewed plan. The order of calls is enforced by the server, not asked for in a prompt.

**codescout:** partial. The dangerous-command gate holds a command and hands back an `@ack_*` handle; a replay runs the held command, not a new one (`get_dangerous` in `src/tools/output_buffer.rs`; the replay is observed in `src/tools/run_command/observe.rs`). That binds one action to one token. No codescout call locks a set of paths before a batch of writes.
