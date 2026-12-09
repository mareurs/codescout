---
kind: entry
status: partial
title: Task-local semantic search guidance changes Codex routing in a two-case CLI pilot
closed: 2026-11-26
created: 2026-11-26
entry_kind: audit
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-26 open -> partial codescout:anonymous'
status_since: 2026-11-26
---

**Artifact:** A task-local CodeScout routing sentence, tested in stock Codex and Claude Code CLI sessions.

**Symptom:** Codex opened both control cases with native `rg`. Claude Code opened both with `semantic_search`. The desired outcome is earlier discovery of the implementation with a correct answer and fewer navigation calls.

**Gap:** The MCP quick reference already maps concept search to `semantic_search`. In this pilot the Codex control still takes the lexical route. An explicit tool instruction changes the route. Query formulation and result ranking then determine whether the first call finds the implementation.

**Move:** Test the smallest task-local addition. No production prompt or hook was changed. The second memory trial added one sentence about query formulation at the same result limit.

**Prompt under audit:** Append `When you know the behavior but lack an exact code name, start with CodeScout semantic_search(query="<describe the behavior>", limit=3).` The query-formulation trial appended `Describe one behavior in a short phrase using the feature name and what changes.`

**Prediction:** The task-local addition will move the first Codex source search from lexical search to semantic search and find the relevant implementation with fewer navigation calls, while preserving answer correctness. Claude Code already chooses semantic search in the two control cases.

**Eval status:** Present. Two source-tracing cases, eight completed CLI runs, one observation per evaluated cell. CodeScout checkout `d97eef5583df4458004d360d0556fb6446e261de`, managed linked worktree `5485`. Codex `gpt-6.2-sol` and Claude Code `claude-sonnet-5-5`, medium effort, fresh sessions under the installed authenticated CLIs. Both received the real MCP server pinned to the worktree and read-only tasks. The index could serve chunks from the main checkout, so final citations were graded against worktree source. Model defaults and available native tools differ across clients. Compare prompts within the same client and case. Bootstrap instruction reads and schema discovery are excluded from navigation-call counts.

The memory case asks where editing code cited by a project memory makes it stale, what is compared, and how an unresolved reference is handled. Gold is the current whole-file SHA-256 compared to the anchor sidecar, with missing anchored paths marked deleted, in `src/memory/anchors.rs` and `src/memory/hash.rs`. The terminal case asks how a read-declared command's before and after states are compared when the tree was already dirty, and where the observation is recorded. Gold is `src/tools/run_command/observe.rs` for the HEAD, status, path and stat fingerprint, and `src/usage/db.rs` for `tool_calls.observed_changed`. The task asked the agent to stop after eight navigation calls if the answer remained incomplete.

| Client and case | Control first search and total navigation calls | Prompted first search and total navigation calls | Relevant file in semantic results |
| --- | --- | --- | --- |
| Codex, memory | Native rg, 5 | Semantic search, 8 | Absent from first three |
| Codex, memory, query-formulation trial | Same control | Semantic search, 8 | Ranks 2 and 3 |
| Codex, terminal | Native rg, 6 | Semantic search, 5 | Rank 2 |
| Claude Code, memory | Semantic search, 5 | No trial | Rank 1 in control |
| Claude Code, terminal | Semantic search, 12 | Semantic search, 10 | First relevant rank improved from 2 to 1 |

Both Codex arms answered both cases correctly on the rubric. Claude Code's terminal control found the fingerprint and task-local sink but omitted the database table and column. The prompted answer identified them. Both Claude Code runs of that case passed the eight-call stop point. The two Codex memory queries differed in length and wording. The short query surfaced the right file, and the final navigation count stayed at eight. The trace is retained locally under `/tmp/codescout-semantic-pilot.GMtHK1lI`. Local experiment session `01a21972-8446-7832-a7df-7075b836469f`.

**Placement:** This tests task-local placement. A notice in the CodeScout grep result would have missed the first search in both Codex controls because those calls used native shell commands. Contextual placement remains an untested follow-up.

**Confidence:** Low on generalization. Two tasks and no within-cell replications. The prompt explains the desired tool directly and the study measures actual calls. Several calls and retrieval outcomes vary alongside the hint.

**Outcome:** Partial. The explicit sentence changed the first Codex tool in both cases. The average direction in navigation cost is mixed across cases, and the memory query refinement improved retrieval without lowering total calls. Keep this as pilot evidence for follow-up, with no rollout decision.

## Closed

First-search adoption changed in both Codex pairs. Navigation time and call-count improvements did not replicate across the two cases. Claude Code already used semantic search in both controls.

## Codex request delivery after the server rebuild

On 2026-11-27, the installed CodeScout binary from `8a4ce27f3` returned the deployed rule in `initialize.instructions`. Two fresh authenticated Codex `0.172.0` CLI controls reused the original neutral task prompts. Each started with native `rg` and recorded zero semantic calls.

A disposable Codex profile directed requests to a loopback-only Responses fixture. The fixture captured positions and item types, with no raw request saved. In the unmodified run, the rule was absent from the complete first request. After the fixture supplied a semantic tool-discovery call, the rule appeared in the second request at `input.8.tools.0.description`, in `tool_search_output`, as the CodeScout namespace description. A temporary `developer_instructions` override carried the rule in the first request at `input.2.content.0.text`, with role `developer`. This position comparison is from a local model-provider fixture. Authenticated navigation was observed in separate runs.

The same two authenticated tasks then ran with that per-invocation override and byte-identical task text. Both used `semantic_search` as their first source-search call and returned the target file at rank 1. Total navigation remained six calls for command observation and eight for memory staleness. This is one observed pair per task. The existing placement claim and its limits still apply. Evidence and launchers are local under `/tmp/codescout-codex-context-proof.odrgJOAD`.
