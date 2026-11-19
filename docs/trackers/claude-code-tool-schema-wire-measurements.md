---
id: '54d345fc968621ec'
kind: tracker
status: active
title: 'Claude Code tool schemas on the wire: measured sizes and what they mean for codescout'
owners:
- marius
tags:
- claude-code
- tool-schema
- token-efficiency
- measurement
time_scope: '2026-11-19'
---

## Summary

We recorded the raw API requests that Claude Code 2.1.328 sends. We measured how big each tool is, for the main agent and for six subagent types. The goal is to learn how Claude Code builds its tools, so that codescout can stay small on the wire.

Three results matter for codescout:

- Claude Code's own tool descriptions are 58% of its tool bytes. The input schemas are 41%. For codescout the split is the other way round. The `doc` tool is about 92% schema (measured by codescout's own budget test, see below).
- The whole built-in tool set of the main agent is 30,566 characters. The codescout advertised surface is budgeted at 57,574 characters. The `doc` tool alone is about 19,600 characters, which is 3.5 times the biggest Claude Code tool.
- In this version, MCP tools are not in the request's `tools` array. Claude Code defers them and lists only their names. The manual page `docs/manual/src/concepts/mcp-resources.md` says the opposite, so it is out of date.

## Method

- A recording proxy sat in front of llm-proxy. It saved every request body in full, before any tool stripping ran.
- We ran `claude -p` twice with one prompt. The prompt asked Claude Code to start one subagent of each listed type with a trivial task.
- Run one used a profile that denies Bash, Edit, NotebookEdit and Write in `permissions.deny`. Run two used a profile with empty settings, so it sent every built-in tool.
- Model: `claude-sonnet-5-5`. Entrypoint: `sdk-cli` (headless). Version: 2.1.328.
- "Chars" means description + JSON schema + tool name. "~tokens" means chars divided by 4. It is a rough estimate, not a tokenizer count.
- Total: 25 requests (13 in run one, 12 in run two).

## What the wire carries

### Main agent tools (profile with empty settings)

| Tool | Description chars | Schema chars | Total chars | ~tokens |
|---|---|---|---|---|
| Workflow | 3,496 | 2,150 | 5,654 | 1,413 |
| Agent | 3,225 | 2,010 | 5,240 | 1,310 |
| ScheduleWakeup | 3,148 | 1,423 | 4,585 | 1,146 |
| Bash | 2,110 | 1,783 | 3,897 | 974 |
| ReportFindings | 574 | 1,896 | 2,484 | 621 |
| ListAgents | 1,433 | 499 | 1,942 | 485 |
| Read | 790 | 1,112 | 1,906 | 476 |
| Skill | 1,417 | 345 | 1,767 | 441 |
| ToolSearch | 952 | 427 | 1,389 | 347 |
| Edit | 360 | 584 | 948 | 237 |
| Write | 240 | 367 | 612 | 153 |
| DeferredToolPlaceholder | 83 | 36 | 142 | 35 |
| **Total (12 tools)** | **17,828** | **12,632** | **30,566** | **~7,641** |

The profile with deny rules sent 12 tools and 31,501 chars. It had no Bash, Edit or Write. It had Glob, Grep and ShareOnboardingGuide instead.

### Subagent tool sets (profile with empty settings)

| Agent type | Tools | Tool chars | System prompt chars |
|---|---|---|---|
| `claude` | 10: Agent, Bash, Edit, ListAgents, Read, ReportFindings, Skill, ToolSearch, DeferredToolPlaceholder, Write | 20,327 | 3,654 |
| `general-purpose` | same 10 tools | 20,327 | 3,255 |
| `Explore` | 7: no Agent, Edit or Write | 13,527 | 3,798 |
| `Plan` | same 7 tools | 13,527 | 4,105 |
| `statusline-setup` | 2: Read, Edit | 2,854 | 14,845 |
| `web-fetch` | 1: WebFetch | 1,061 | 6,129 |

The main agent system prompt was 6,929 chars (7,250 in the profile with deny rules).

### How the pieces reach the model

- **Deferred tools.** No `mcp__*` tool was in `tools[]` in either run. A placeholder tool and `ToolSearch` stand in for them. The names of the deferred tools sit in one message block, one name per line. That block lists 21 `mcp__codescout__*` names. The manual says codescout has 22 tools. We did not check the difference.
- **MCP server instructions.** The codescout instructions were 1,852 chars in this capture. They travel in the same message block, not in the system prompt.
- **Denied tools.** A tool that `permissions.deny` names is absent from `tools[]`. The proxy never sees it. We confirmed this by comparing the two profiles.
- **Bash.** Its description is now 2,110 chars. An older measurement (version 2.1.126) gave 12,404 chars. The heading `# Committing changes with git` is gone. Its schema has these properties: `command`, `timeout`, `description`, `run_in_background`, `dangerouslyDisableSandbox`.
- **Subagent handback.** Subagents in the profile with deny rules also received a `SubagentHandback` tool (583 description chars). Subagents in the empty profile did not. We did not find the cause.

## What this changes for codescout

- The test `tool_surface_under_budget` in `src/server.rs` already counts description + schema + annotations. Its budget is `TOOL_SURFACE_CHAR_BUDGET` (57,574 at the time of writing). A comment on that constant, dated 2026-11-13, gives the `doc` row as 19,692 chars: 1,625 description and 18,067 schema. So the schema is where codescout's bytes are.
- The manual pages `docs/manual/src/concepts/mcp-resources.md` and `docs/manual/src/concepts/tool-description-diet.md` describe a 300-char description cap and say Claude Code re-sends every MCP tool description every turn. The second claim does not match this capture. A search for `under_budget` in the Rust sources finds only `tool_surface_under_budget` as a definition. The comment in `src/tools/core/types.rs` still cites `tool_descriptions_stay_under_budget`.
- Because MCP tools are deferred, the cost of a codescout tool starts when `ToolSearch` loads it. After that the schema travels in later requests. We did not capture that case.
- Claude Code removes tools by agent type. Explore and Plan get no Agent, Edit or Write. This is a model for codescout: a subagent that only reads could receive a smaller surface.

## Loaded MCP tool on the wire

We ran one more capture: `claude -p` 2.1.328, model `claude-opus-5-5`, started from a scratch directory outside the repository. The prompt asked Claude Code to load `mcp__codescout__tree` with `ToolSearch`, call it once and reply DONE. The run made 3 requests and the call succeeded.

| Request | Tools in `tools[]` | Tool chars | Change |
|---|---|---|---|
| 1 | 11 | 29,055 | No `mcp__*` tool. |
| 2 | 12 | 30,373 | `mcp__codescout__tree` appears (+1,318 chars). |
| 3 | 12 | 30,373 | Same set. The loaded tool stays in later requests. |

- The loaded tool is a full entry: `name`, `description`, `input_schema` and `defer_loading`. It has no `annotations` key.
- Its description is 164 chars. The `advertised_surface` row for `tree` also has 164.
- Its schema is 1,081 chars when serialised compactly as UTF-8. The `advertised_surface` row for `tree` has 1,081. The first number the script printed was 1,134. The script uses the default `json.dumps`, which adds spaces. The comment on `TOOL_SURFACE_CHAR_BUDGET` already warns about this.
- The 43 annotation chars of the `tree` row are counted by `advertised_surface` but did not reach `tools[]` in this capture. The `symbols` and `read_file` rows also carry 43. So the test over-counts the wire by 43 chars for each tool that has annotations. We did not check where annotations travel, if anywhere.
- The wire adds the tool name, 20 chars for `mcp__codescout__tree`.
- `advertised_surface` total is 57,443 chars for 21 tools. The budget is 57,574, so the headroom is 131 (measured with `cargo test --lib tool_surface_report_lengths`).

What this means: the `advertised_surface` numbers match the wire for description and schema, for this one tool.

### The `doc` tool on the wire

We ran a second capture on 2026-11-19: `claude -p`, model `claude-sonnet-5-5`, same recipe. The prompt loaded `mcp__codescout__doc` with `ToolSearch` and did not call it. The run made 2 requests.

| Request | Tools in `tools[]` | Tool chars | Change |
|---|---|---|---|
| 4 | 11 | 28,568 | No `mcp__*` tool. |
| 5 | 12 | 48,192 | `mcp__codescout__doc` appears (+19,624 chars). |

- The entry has `name`, `description`, `input_schema` and `defer_loading`, like `tree`. It has no `annotations` key.
- Wire description: 1,484 chars. Wire schema: 18,121 chars (compact JSON, `ensure_ascii=False`). With the 19-char name this gives the +19,624 of the table.
- `advertised_surface` (`cargo test --lib tool_surface_report_lengths`, working tree) gives 1,482 and 18,119 for the same tool. The wire is 2 chars larger in both parts. For `tree` the two agreed exactly.
- We did not find the cause of the 2 chars. Non-ASCII text does not explain it: the description has 3 em dashes and the schema has 42, and a byte count would give a larger gap. The MCP server in the capture run was the installed `target/release/codescout` (built 2026-11-19 15:49 from an unknown tree), not the tree that the test measured. A build that differs from the working tree is a hypothesis, not a finding.
- A session that loads `doc` pays about 19,600 chars in every later request of that session. A session that does not load it pays nothing for it.

## Where the measuring tools live

The tools are in the llm-proxy project, not in this repository. Read them before you dispatch an Explore agent for the same question.

- Project: `/home/marius/agents/llm-proxy` (Rust reverse proxy between Claude Code and the Anthropic API).
- `scripts/capture_tool_schemas.py`: `serve` saves every request body in full. `report` sizes each tool, per agent type. This tracker's numbers come from it.
- `scripts/record_shim.py`: the recording proxy that the script reuses. It keeps only counts.
- `scripts/thinking_by_session.py`: what Langfuse received. It is not needed for tool sizes.
- `docs/trackers/observability-instruments.md` in llm-proxy: what the proxy can and cannot see, and the routing trap. A profile pins `ANTHROPIC_BASE_URL`, so an export does not route a client.
- `docs/research/claude-code-context-overhead.md` in llm-proxy: the older measurement, for version 2.1.126. Its Bash figure is out of date.
- Proxy tool stripping: `STRIP_TOOLS` in the llm-proxy `.env`, and `scripts/proxy-override.sh` for one session.

## Not verified

- The wire size of the other 19 codescout tools after `ToolSearch` loads them. Only `tree` and `doc` are captured.
- The cause of the 2-char gap between the wire and `advertised_surface` for `doc`.
- Whether the 43 annotation chars of a tool reach the model in any form.
- The agent-type labels for run two. We matched them by request order. We confirmed that order from the `tool_use` list of run one only.
- Interactive-only tools (for example AskUserQuestion). Headless mode does not send them.
- The `claude-code-guide` agent type. It did not run.
- Any version other than 2.1.328.
- Token counts. The `~tokens` values are chars divided by 4.

## Next steps

1. Done on 2026-11-19 for two tools (`tree` and `doc`): see the section "Loaded MCP tool on the wire". The other 19 tools are not captured.
2. Answered by existing direction, as of 2026-11-19: the plan `docs/superpowers/plans/2026-11-19-nine-doc-actions-leave-the-mcp-list.md` (id `323cb52d9b593b2f`, status draft) hides 9 of the 18 `doc` actions from the MCP list and frees at least 2,351 chars. It keeps `TOOL_SURFACE_CHAR_BUDGET` at 57,574 on purpose (its ruling R3), so the ratchet does not tighten. Its ruling R7 is unverified: whether a client accepts an action that the advertised enum lacks. The wire captures here show that the schema on the wire is the advertised one, so Task 7 of that plan can use the same recipe.
3. Done on 2026-11-19 and committed in `95f7852af` (gate green): the manual pages `mcp-resources.md`, `tool-description-diet.md` and `tool-usage-doctor.md`, and the comments in `src/tools/core/types.rs`, now match the deferred-tool capture and the real test name `every_tool_description_is_under_its_cap`. The tool count in the manual is 21, as in `src/server.rs`. One claim stays unchecked: that the default cap is 300 characters for every tool except `doc` and `librarian`. The code shows it, but no run confirmed it.
4. Decide whether a read-only mode should advertise a smaller tool set.

## Reproduce

The script is `llm-proxy:scripts/capture_tool_schemas.py`. Its docstring holds the full recipe.

- Run `scripts/capture_tool_schemas.py serve --dir <dir>` from the llm-proxy repository. It reuses `scripts/record_shim.py` and saves every request body in full. It never writes the auth headers.
- Send one `claude -p` run through it. An export of `ANTHROPIC_BASE_URL` does not work, because profiles pin it. Use `--settings '{"env":{"ANTHROPIC_BASE_URL":"http://localhost:8098"}}'`.
- Run `scripts/capture_tool_schemas.py report <dir>` to size the tools. Use `--min-index N` to isolate one run.
- Use a profile with empty settings if you need the full built-in tool set. A `permissions.deny` rule removes the tool from the request.
- The capture holds the client's session context and `CLAUDE.md` text. Keep it out of the repository.

## Related

- `docs/architecture/mcp-channel-caps.md`
- `docs/issues/2026-11-06-wire-verifier-assumes-eager-mcp-tools.md`
- `llm-proxy:docs/research/claude-code-context-overhead.md` (the older measurement, version 2.1.126)
