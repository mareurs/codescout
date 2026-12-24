---
kind: entry
status: done
title: 'prompt-tests: test an unmerged prompt change with two binaries off one tree and claude -p, not by merging it'
closed: 2026-12-24
created: 2026-12-15
entry_kind: lesson
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**Rule:** to test a change to what codescout serves (server_instructions, a guide, a tool description) before you merge or release it, build two release binaries from one commit, with the old text restored in one throwaway worktree (`scripts/with-slot.sh cargo build --release`, copy the binary to `~/.cache/codescout-ab/<arm>/`). Start each through a scenario's `setup.mcp_config`, disallow the native tools, and score the real calls from the trace. Follow `prompt-engineering/scenarios/ab-laws-a70/README.md`. Run a one-run pilot first, and give a stimulus on which the arm WITH the text can fail, or both arms sit at the floor.

**Applies when:** you are about to merge a prompt-surface change to `experiments` that no proposal-layer arm can test (an MCP-served prompt, a tool description), or you are told that a change "needs a release to be measured".

**Because:** [[2026-12-15-prompt-tests-two-binaries-built-off-one-tree-test-an]]

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-prompt-tests-run-one-pilot-of-the-arm-that-should-fail]]
