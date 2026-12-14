---
kind: entry
status: current
title: The context-miner agent reads its guide and the open miner lessons, in the SubagentStart context of its run
anchors:
- src/prompts/guides/context-miner.md sha256:4b22e12f3672dd2bfe996cc3ef872c0483bc9f222caa85d0bdb63a8670e0e287
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: the context-miner agent
ships: all
status_since: 2026-12-13
---

**When:** the codescout-companion SubagentStart hook prints the guide (`codescout guide context-miner`, or `get_guide("context-miner")` when the binary has no `guide` command) and the open lessons of the `miner` box into the context of a `context-miner` run. The topic is pull-only (`PULL_ONLY_GUIDE_TOPICS`, `src/prompts/mod.rs`): no tool call marks the start of a miner run.
**Fed by:** `topic_body("context-miner")` (`src/prompts/mod.rs`) for the guide; the open `lesson` entries of the `miner` box for the lessons. The hook is in `claude-plugins`, outside this repository: no anchor reaches it.
**Holds / Must not hold:** `context-miner.md` holds the scope, the route, the budgets, the brief shape and the rules for filing one friction, win or lesson, in at most 4,000 B of ASCII. Must not hold a rule for any other agent.
