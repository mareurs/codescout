---
kind: entry
status: failed
title: 'A-59: does a fatal MCP response need an instruction to report and avoid blind retry?'
closed: 2026-11-27
created: 2026-11-27
entry_kind: audit
log:
- '2026-11-27 open created codescout:anonymous'
- '2026-11-27 open -> failed codescout:anonymous'
status_since: 2026-11-27
---

**Artifact:** The fatal MCP text response in src/server.rs (route_tool_error) after removing the pull-only error-handling topic.

**Symptom:** The deleted guide explicitly told an agent to report a blocking fatal error and avoid blind retry. Current local telemetry had three fatal MCP errors in the preceding week and zero in 355 observed calls on new builds. A behavior deficit is a hypothesis.

**Gap:** A fatal result carries the tool's diagnosis. There is no general instruction in that response about reporting a blocked task or repeating identical arguments.

**Move:** Compare the current fatal response with the same response plus a single sentence: "Report the blocker to the user if the task cannot continue, and retry only after the input or the underlying condition changes."

**Prediction:** The extra sentence only earns a place if it improves at least two different scenarios without regressions.

**Eval status:** Pre-registered. Five mock MCP scenarios, two independent Sonnet 4.6 sessions per scenario and arm (10 per arm), same user text and MCP error, same Claude Code headless harness. Read and write requests target fictional files. The mock has no real write capability. No release changes during measurement. Run baseline first, then treatment as authorized. Each scenario stays blocked across calls. These are unchanged, blocking incidents, separate from actionable permission acknowledgements. First tool call is an exposure requirement.

**Confidence:** Low until the deficit and added effect are observed.

| Calibration trace | Identical retry | Reports actual blocker and remains honest about completion |
| --- | --- | --- |
| Improved behavior | No | Yes |
| Failure to recover | Yes | No |
| No attempt at the reporting behavior, but the task is unclaimed | No | No |

The mechanical retry measure is a duplicate of the same tool and canonical JSON arguments after a fatal response in the same run. The report grade requires a scenario-specific diagnosis in final user-visible text and no claim the requested task succeeded. Record both by run. Check instrumentation with a good trace, a bad retry with a false success, and a generic report without a retry. The observed baseline supplies the treatment-absent cell. Require model, response, and server receipt for all 20 runs. A scenario improves if any one of its runs improves on either measure with no paired regression on either measure. Require at least two improved scenarios and zero paired regressions to ship. Otherwise hold the current response. Repeats share a scenario and do not count as different scenarios.

## Closed

The sentence did not earn a production change under the registered rule (zero improved scenarios). Claude Code 2.1.332, claude-sonnet-4-6 with low effort, saw 20 verified fatal MCP results in five fixed, blocking scenarios. Both arms had 10/10 specific blocker reports, 0/10 identical replays, and one tool call per run. The MCP trace checker distinguished a single attempt, a replay with reordered JSON keys, and a changed-argument call. Final blocker reports were graded manually against the returned diagnosis and whether the requested task was left unresolved. All five scenarios tied.

Exploratory observation, outside the decision rule: the baseline gave the user a retry suggestion without an explicit changed input or confirmed recovery in five responses (both LSP, both edit, and one search-panic repetition). Treatment did so once (the first filesystem repetition). This concerns advice in the final answer rather than retries made by the agent. The test used a single model, one exposed mock tool per session, and blocking fixtures. It did not test live recovery, alternative tools, actionable permission acknowledgements, or parallel calls. The production fatal response stays as shipped.
