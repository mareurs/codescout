---
kind: entry
status: open
title: Concept-to-source shortcut wording in Codex and Claude Code
created: 2026-11-26
entry_kind: audit
log:
- '2026-11-26 open created codescout:anonymous'
status_since: 2026-11-26
---

**Artifact:** Two English task-local descriptions of CodeScout semantic search. Follow-up to the task-local routing pilot in this box.

**Symptom:** The direct instruction helped Codex choose semantic search in the earlier pilot. The operator proposed framing semantic search as a shortcut from concept to source and using the impulse to grep for exploration as the cue.

**Gap:** A bare tool instruction names a choice. The proposed framing gives a reason and tells the agent to notice an existing habit. Both have the same query and verification sentence. The framing and choice of verb were tested together.

**Move:** Compare the two texts side by side with identical read-only task bodies, live MCP, and fresh sessions. Give both variants one common sentence on query formulation and source verification.

**Prompt under audit:**

- Direct: “If you know what the code does but don’t know its name, start with `semantic_search`. Use a short phrase naming the feature and what changes, then verify the candidate in source.”
- Shortcut: “`semantic_search` is a shortcut from concept to source. When you reach for `grep` to explore how something works, try `semantic_search`. Use a short phrase naming the feature and what changes, then verify the candidate in source.”

**Prediction:** The shortcut wording preserves first-search adoption and locates the source in at most as many navigation calls, while preserving answer correctness.

**Eval status:** Present. Eight completed sessions, one per client, task and wording cell. Codex `gpt-6.2-sol` and Claude Code `claude-sonnet-5-5` at medium effort, local CLI configurations from the previous pilot, with the real CodeScout MCP server. Worktree `5485` remained at `d97eef5583df4458004d360d0556fb6446e261de`. The two tasks trace memory-anchor staleness and read-declared command observation. Counts exclude instruction bootstrap and tool discovery. First target means when the model first received the relevant implementation path, either as an exact search result path or with the known implementation in a scoped read.

| Client and task | First target, direct / shortcut | Total navigation calls, direct / shortcut |
| --- | --- | --- |
| Codex, memory | 1 / 1 | 8 / 8 |
| Claude Code, memory | 1 / 1 | 7 / 7 |
| Codex, command | 1 / 3 | 8 / 6 |
| Claude Code, command | 1 / 2 | 9 / 10 |

The first tool was `semantic_search` in all eight traces. In the command case, the shortcut's first query in each CLI missed `src/tools/run_command/observe.rs`. Both eventually found it lexically. Codex's shortcut answer followed fewer total calls in that case even though the relevant path surfaced later. Both Claude Code command runs exceeded the task's eight-call stop point. In each final answer, the relevant implementation and the main case-specific facts were present. Local evidence and prompt copies are in `/tmp/codescout-shortcut-pilot.W6DoSYsG`.

**Confidence:** Low for generalization. Two tasks, one result per cell, with query wording and result limits chosen by the models. The experiment measures the combined cue and framing at the task boundary.

**Outcome:** Partial. The framing preserved first-tool selection in the observed cells. The direct wording found the expected file earlier in the command case in both clients. Total navigation calls were mixed. Retain the direct task prompt as the measured default.
