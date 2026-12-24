---
kind: entry
status: dropped
title: Measure Codex semantic search on natural concept-to-code episodes
closed: 2026-12-24
created: 2026-11-26
entry_kind: measurement
log:
- '2026-11-26 blocked created codescout:anonymous'
- '2026-12-24 blocked -> dropped codescout:c659121b-e67e-423d-8549-9ff0ae95ca91'
status_since: 2026-12-24
topics:
- tool-usage
- semantic-search
---

**What:** Measure ordinary Codex concept-to-code navigation after installing the CodeScout routing rule in the user's single Codex profile.

**Why it matters:** Controlled tasks establish initial instruction delivery and a change in first search. The operational question is how many source-navigation calls it takes to reach a relevant implementation in everyday work.

**Waits on:** The first 20 eligible natural episodes after the rollout. Review the running sample on 2026-12-04. If 15–19 are available at that review, report their results as provisional and continue to 20. With fewer than 15, report only the exposure and collection status.

**Rollout boundary:** Installation was confirmed at 2026-11-26 22:59:46.123 UTC in Codex rollout `01a21972-8446-7832-a7df-7075b836469f`, line 3076. The profile file can change later. Use the installation confirmation and the session's startup context to establish exposure. Earlier loaded sessions need their own recorded evidence of the new developer instruction to enter the treated cohort.

**Initial observation:** At the first checkpoint on 2026-11-26 just after 23:09 UTC, the scanned local `~/.codex/sessions` data contained zero eligible post-rollout episodes for the codescout checkout and its linked worktrees. Four apparent operator messages after the cutoff belonged to earlier root sessions. The sole new matching rollout in that scan was marked `guardian_review`. The active profile still held the rule. The post-installation smoke run is excluded.

**Sampling:** Scan actual operator turns in the local Codex rollouts for the codescout checkout and its linked worktrees, from the cutoff through the time of analysis. In chronological order, accept a task when its starting context describes what a piece of code does and the implementation path or exact name still needs to be located. Label eligibility from the task and prior context before inspecting the chosen tool or the result. Exclude this experiment thread, staged trials, guardian reviews and their transcript copies, and turns that already provide an exact implementation path, symbol or literal for the initial lookup. Deduplicate repeated records by session and turn. Keep each eligible episode's session ID and start line. Verify exposure from the startup developer context when present in the rollout. Mark otherwise uncertain sessions separately.

**Measurements per episode:**

- First code-navigation operation and whether it used `semantic_search`, native `rg`, MCP `grep`, or a symbol or file operation.
- Number of individual source-navigation calls through the first response that exposes the relevant implementation file. Check that file against source or a later verified read before assigning relevance. Count successful source discovery independently of the assistant's claims about its own tool usage. An episode without an established source is unresolved. Report it explicitly.
- For the first semantic attempt, record a relevant path in the first three displayed entries, including an inline buffer summary that exposes that path. Record service error, empty result, reformulation and lexical fallback as observed. A displayed summary and its backing buffer are one result. Record a path discovered in a verification read separately from the first path visible to the agent.

Read native searches from the transcript. Use `.codescout/usage.db` for MCP outcomes and query corroboration where rows are available. In batched Codex `exec`, count observed nested navigation invocations or record the count as unknown. Keep shell pipelines as one shell call. Exclude bootstrap reads of instructions and schema discovery from source navigation.

**Next step:** Score the first qualifying cohort and report the denominator, median calls to the first relevant file among resolved episodes, unresolved count, first-tool choices, and representative verifiable misses. Compare the same rubric on a pre-rollout natural sample if enough comparable episodes exist. Use the controlled pilot values as context. If first-tool adoption increases but reaching source takes the same number of calls, examine the observed misses before proposing another wording change.

**Done when:** At least 15 eligible natural treated episodes have been graded, the comparison and exposure limits are recorded, and the next decision follows from those observations. Collect through 20 when available.

## Exposure checkpoint at 23:20 UTC

The operator's first observed root session with an explicit startup exposure marker was `01a21a22-d9db-71e3-b93e-de430d02c373`. The developer instruction appears at rollout line 5 and the operator asks to resolve frictions at line 14. The agent opened the two friction records at line 48. The records provided literal CLI errors for `box add` and `box find --tag`; at line 124 the agent made a lexical search using those literal errors. This is an exact-text lookup after exposure. It is outside the concept-to-code sample, which remained 0 at this checkpoint.

The active and archived transcript roots were inspected separately. For the window starting 2026-10-27 UTC, the local active root scan matched seven non-subagent, non-guardian rollouts to this checkout or a linked worktree, including the exposed session. The archived root held one JSONL file and yielded no match for that project scope. The historical tool-call totals use a different denominator from eligible concept episodes. Omit a historical adoption rate until comparable historical episodes can be graded from their starting context.

## Closed

The operator dropped it on 2026-12-24 (the operator's decision log, entry 2026-12-24-codex-semantic-search-measurement-in-codescout-the-operator). No task was ever graded.

- `~/.codex/sessions` holds no session from 2026-11-26 to 2026-12-21, so the exposure evidence cited above is gone. The cause is not known.
- The routing rule is not in `~/.codex/config.toml` or its two backups, and there is no `~/.codex/AGENTS.md`.
- `semantic_search` is a retired name since 2026-12-02 (7004a3387); the tool is `search_by_description`.
- The 10 Codex sessions left for this checkout (2026-12-22 and 2026-12-23) are technical probes or empty.

To ask the question again, file a new measurement with a rule that names the current tool and a new cutoff. The sampling and scoring rules above can be used again.
