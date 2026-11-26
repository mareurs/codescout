---
kind: entry
status: partial
title: Native search miss hook pilot in Codex and Claude Code
closed: 2026-11-26
created: 2026-11-26
entry_kind: audit
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-26 open -> partial codescout:anonymous'
- '2026-11-26 edited:title codescout:anonymous'
status_since: 2026-11-26
---

**Artifact:** A one-shot native shell `PostToolUse` advisory suggesting CodeScout semantic search after a literal miss. Follow-up to the task-local routing pilot in this box.

**Symptom:** In the earlier free-choice controls, both Codex runs started source discovery in native shell. A notice in CodeScout grep would have missed those first calls. Claude Code started with semantic search in both earlier controls.

**Gap:** The decision after an unsuccessful native search is a different moment from the first tool choice. A contextual hook can reach both CLIs, but the host must expose a reliable predicate and the model must change a useful action.

**Move:** Compare a silent observer with the same observer emitting a one-shot advisory in a disposable profile. The task explicitly requested the first, standalone command `rg -n -F 'the terminal action quietly changed an already dirty checkout' src`. The seed returned exit 1 with empty stdout and stderr in preflight. No default hook or installed profile was changed.

**Prompt under audit:** `[cs-hint] The literal search returned no matches. For a behavior without an exact code name, try CodeScout semantic_search with a short phrase naming the feature and what changes, then verify the source.`

**Prediction:** After a literal miss, the hook should increase the share of immediate semantic searches and reduce the navigation needed for a correct answer. Evaluate model-visible delivery independently of model behavior.

**Eval status:** Present. One scenario, two fresh runs per arm per CLI, eight completed runs. Models were Codex `gpt-6.2-sol` and Claude Code `claude-sonnet-5-5`, medium effort. Worktree `2b3b` at `d97eef5583df4458004d360d0556fb6446e261de`; the CodeScout MCP server was pinned to it. The task was byte-identical across all runs and asked for the before-and-after fingerprint used by a foreground read-declared command and the `tool_calls.observed_changed` column. Bootstrap reads and tool-schema discovery were excluded. Navigation counts below include the seed. The first diagnostic controls were ephemeral in Codex and preceded calibration of the hook's event decoder. They delivered no hint and the clean misses are visible in their native results. The remaining Codex sessions persisted their rollouts only in scratch.

| CLI | Immediate semantic search, control | Immediate semantic search, hint | Navigation calls, control | Navigation calls, hint |
| --- | --- | --- | --- | --- |
| Codex | 1/2 | 0/2 | 8, 8 | 9, 7 |
| Claude Code | 0/2 | 2/2 | 7, 5 | 5, 7 |

Both Claude Code treatments returned `src/tools/run_command/observe.rs` at rank 1. Each Claude Code control and treatment reached that file on its second navigation call. Codex controls reached it on calls two and three; Codex treatments on call two in both runs via shell. All eight answers covered the before-and-after fingerprint, size and modification time, the database column, and the limit on causal attribution. The Codex nine-call run exceeded the task's stop point.

**Placement:** Both Codex treatment rollouts contain the advisory in a developer message, before the next source-search call. Both Claude Code streams show a successful hook response with the advisory before `semantic_search`. Claude Code reported `returnCodeInterpretation: No matches found` on the Bash response. The observed Codex hook payload had empty `tool_response` and no exit-code field; the exec trace separately recorded exit 1. The Codex prototype relied on the exact calibrated command. Empty output is not established as a generic Codex no-match detector.

**Confidence:** Low on production reach and performance. The initial miss was forced, the scenario was shared by all eight runs, and the existing production hook stack was outside this controlled test. Both earlier free-choice Codex controls began with exit-0 shell searches, so a strict no-match hook would not have triggered after either opening search. The same one-byte `Cargo.lock` difference as the prior worktree appeared during the pilot and was left as observed; the compared navigation uses the pinned Rust sources. Local traces and scripts are in `/tmp/codescout-context-pilot.et6sPXEL`.

**Outcome:** Partial. Both clients delivered the advisory. Claude Code changed its immediate tool choice in both pairs. Codex did not follow it in either treatment. The mean navigation-call count was unchanged in each CLI. Keep the result as controlled evidence for placement and expose no new default advisory from this pilot.

## Closed

The hook reached both clients. The immediate switch to semantic search replicated in Claude Code. Codex continued in shell after both notices. Navigation-call means were unchanged in both clients.
