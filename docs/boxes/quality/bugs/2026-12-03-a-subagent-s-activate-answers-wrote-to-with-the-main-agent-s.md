---
kind: entry
status: fixed
title: a subagent's activate answers wrote_to with the main agent's project, though it wrote nothing there
closed: 2026-12-03
created: 2026-12-03
entry_kind: bug
log:
- '2026-12-03 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-03 open -> landed codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-03 landed -> fixed codescout:648b7f33-a105-4903-aafc-63966f8241ed'
status_since: 2026-12-03
---

**Observed (2026-12-03, live):** a subagent ran `workspace(action="activate", path=<probe-b>)`. The answer held `"project_root": "<probe-b>"`, `"abs_path": "<probe-b>"` and `"wrote_to": "<the main agent's project>"`. The main agent's own activate also answered `wrote_to` with the project it left.

**Cause (read, not tested):** `annotate_write_root` in `src/tools/core/types.rs` runs with the root resolved before the call, and an activate counts as a write. It adds the field when that root has linked worktrees.

**Why it matters:** the field says where a write landed. A subagent can read it as: my activation, or my next write, goes to the parent's checkout.

**Fix direction:** do not annotate `wrote_to` or `abs_path` on `activate`.

## Fix provenance

- **SHA:** `08e37c17217cfa29123a800bc290288c6f4eaaaa` (`experiments`)
- **patch-id:** `8785c098b8637710164f1ef8d568af6073ca5e33`

## Closed

Fixed in `08e37c172` on `experiments`: `Tool::call_content` adds no `wrote_to` to a call that `lifts_write_block` (an activate). Test `an_activate_does_not_claim_a_checkout_it_wrote_to` was red before the change. `abs_path` stays: it names the path the caller asked for. A running server needs a rebuild and `/mcp`.
