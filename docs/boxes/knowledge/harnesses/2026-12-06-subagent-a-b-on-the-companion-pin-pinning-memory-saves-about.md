---
kind: entry
status: live
title: 'Subagent A/B on the companion pin: pinning memory saves about one request per use; pinning tree changed nothing'
created: 2026-12-06
entry_kind: finding
evidence: primary
harnesses:
- Claude Code
- codescout
log:
- '2026-12-06 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-06
source: headless claude -p A/B, 40 runs, subagent transcripts
status_since: 2026-12-06
---

**Valid:** conditional — the `PIN` list or the subagent guidance text of codescout-companion changes, or Claude Code changes how subagents load deferred tools

**Claim:** In a subagent, pinning `memory` saves about one model request each time the subagent needs it; pinning `tree` changed nothing, because the subagent counted files with Bash in every run, pinned or not. No subagent failed to reach `memory` when it was deferred: it loaded it with ToolSearch.

**Method (2026-12-06):** two copies of codescout-companion 1.26.4 that differ only in `PIN` (arm "unpin" drops `memory` and `tree`), each loaded with `--plugin-dir` while the installed plugin is disabled. Positive control: `/context` shows loaded MCP tools 6.7K (pin) against 5.4K (unpin) tokens. Each run is one headless `claude -p` main agent (default model claude-sonnet-5-5, profile claude-kat) that dispatches one general-purpose subagent. Variant "brief": the main agent writes the brief; variant "verbatim": it must pass the task text unchanged. 5 runs per task, variant and arm, arms alternated; 40 runs. Graded from the subagent transcripts (`projects/<project>/<session>/subagents/agent-*.jsonl`): tool calls, the `SubagentHandback` answer, requests, input tokens. Runner, grader and output are attached.

**Numbers:**

| Task | Variant | Arm | Target tool | ToolSearch | Correct | Requests | Input tokens |
|---|---|---|---|---|---|---|---|
| memory | brief | pin | 5/5 | 1/5 | 5/5 | 2.2 | 77.7K |
| memory | brief | unpin | 5/5 | 5/5 | 4/5 | 3.6 | 126.0K |
| memory | verbatim | pin | 5/5 | 0/5 | 5/5 | 2.2 | 75.0K |
| memory | verbatim | unpin | 5/5 | 5/5 | 5/5 | 3.0 | 102.2K |
| tree | brief | pin | 0/5 | 0/5 | 5/5 | 2.0 | 69.5K |
| tree | brief | unpin | 0/5 | 0/5 | 5/5 | 2.0 | 67.0K |
| tree | verbatim | pin | 0/5 | 0/5 | 5/5 | 2.0 | 69.1K |
| tree | verbatim | unpin | 0/5 | 0/5 | 5/5 | 2.0 | 66.9K |

- Each extra subagent request re-sends the whole prefix (about 34K tokens here), so an unpinned `memory` costs about 27K-48K more input tokens per subagent that uses it. The pin costs 835 tokens on every request.
- The main agent's brief always added "If the codescout tools are deferred, load them first with ToolSearch" for the memory task. With `memory` pinned, one subagent of five obeyed it and searched for a tool it already had. In the unpin brief arm, 3 of 5 subagents also loaded `workspace`, which added requests.
- Pinning `tree` cost about 2.2-2.5K input tokens per two-request subagent (about 1.3K per request) for no use in this task.

**Caveats:** n=5 per cell, one model, two small tasks; the tree task (count the files of one folder) may not stand for the overviews `tree` is used for. Cache pricing is not modelled: most of the repeated prefix is a cache read. Side observation: in 12 of 40 headless runs the main agent's final result was empty, because it replied before the subagent's SubagentHandback message arrived; the subagent transcripts hold the answers.

**For codescout:** The data supports keeping `memory` in `PIN` and gives no support for keeping `tree` there. The guidance line that tells a subagent to ToolSearch a codescout tool costs a request when the tool is already pinned.

## Now

2026-12-06: acted on, with the operator's approval. claude-plugins:2d2a27e6 removes `tree` from `PIN` (about 436 tokens per request), keeps `memory`, and makes the SessionStart line offer only deferred tools to ToolSearch (`select:mcp__codescout__references,mcp__codescout__workspace` while the pin is active; `symbols` too when block_reads is false). `PIN` and the block_reads rule now live in `codescout-companion/hooks/core/pin.mjs`.

2026-12-06: live. codescout-companion 1.26.5 (claude-plugins:3a929c8c) contains 2d2a27e6, and the 1.26.5 cache of all five profiles holds the new `PIN`. A new kat session (`claude -p "/context"`) reports "MCP tools" 6.2k, against 6,616 before; the nine pinned tools sum to 6,180. A session that was running before the release still had `tree` loaded after `/reload-plugins`; a new session is needed.
