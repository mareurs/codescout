---
kind: entry
status: open
title: A long job wakes the agent when it ends, and the agent is told not to poll
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: policy
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: Claude Code/Bash, McpTaskCheck, Skill
status_since: 2026-12-13
surface: tool-description
---

**Valid:** dated 2026-12-13

**Quote:** `Bash`: "`run_in_background` runs the command detached … re-invokes you when it exits … do not poll its output file while waiting." `McpTaskCheck`: "Never use it to wait for a task or to poll it: the result comes in a task notification."

**Client mode:** the `Bash` quote is from the interactive client. A headless `claude -p` (2.1.346, capture of 2026-12-13) sends a `Bash` text with "re-invokes you when it exits" but without "do not poll its output file while waiting", so the quote check reads `changed` on a headless capture.

**Pattern:** push over poll. A poll costs a turn and its context each time; a wake costs one.

**codescout:** has. `run_command` takes `run_in_background`, and the companion hook wakes the session (the `run_command` hint, `src/tools/run_command/inner.rs`: "end your turn: a wake message arrives when the job ends"; the `project-activation-bootstrap` guide: "Do not poll").
