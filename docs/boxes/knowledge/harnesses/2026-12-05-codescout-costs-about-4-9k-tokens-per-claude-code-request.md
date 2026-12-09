---
kind: entry
status: live
title: codescout costs about 6.6K tokens per Claude Code request; its own pin list, not Claude Code, picks the 10 up-front tools
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- Claude Code
- codescout
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
- '2026-12-06 edited:title codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: scripts/probe_tool_surface.py; codescout-companion hooks/register.ts
status_since: 2026-12-05
---

**Valid:** conditional — the `PIN` list in codescout-companion `hooks/register.ts`, the `alwaysLoad` mark in `src/server.rs` `advertised_mcp_tools`, or the served tool set changes

**Claim:** codescout's `tools/list` costs 26,532 chars (about 6.6K tokens, bytes/4) per request in a harness that loads every tool. In Claude Code, the up-front tools cost 19,575 chars (about 4.9K tokens) per request. The 8 deferred tools carry 1.31 % of calls. The up-front set is chosen by codescout's own stack, not by Claude Code.

**Numbers (2026-12-05, live binary `~/.cargo/bin/codescout`, `python3 scripts/probe_tool_surface.py --binary ~/.cargo/bin/codescout --json`; calls from this repository's `usage.db`, 2026-11-05 to 2026-12-05):**

| Group | Tools | Chars | ~Tokens | Share of calls |
|---|---|---|---|---|
| up front | 10 | 19,575 | ~4.9K | 98.69 % |
| deferred | 8 | 6,957 | ~1.7K | 1.31 % |

- Why up front: the companion mod hook `tool.describe` returns `isDeferred: false` for `PIN` = `run_command`, `read_file`, `edit_file`, `create_file`, `grep`, `tree`, `symbols`, `edit_code`, `memory` (claude-plugins `e61507c0`, 2026-11-28; installed 1.26.4 holds the same list), only while `block_reads` is not false. The server marks `search_by_description` with `_meta["anthropic/alwaysLoad"]` (`3d775785e`, 2026-11-28). 9 + 1 = the 10 tools seen loaded in the session's system prompt.
- The stated reason for the pin (code comment, no n given): behind ToolSearch a subagent chose Bash first; with the schema in the list it chose the codescout tool.
- Low-use up-front tools: `memory` 2,438 chars for 0.57 % of calls; `tree` 1,288 chars for 0.15 %; `search_by_description` 1,490 chars for 0.01 %.
- `search_by_description` had 0 calls in the window before its preload, and 26 of 61,938 calls (0.04 %) from 2026-11-28 on.
- Ruled out as the cause: profile settings and `.claude.json` (no `alwaysLoad`, no `ENABLE_TOOL_SEARCH`), the llm-proxy on localhost:8082 (it only removes `STRIP_TOOLS` names), and Claude Code feature flags (none names a codescout tool).

**Calibration:** `cargo test --lib tool_surface_report_lengths -- --nocapture` sums the maximal set: 20 tools, 41,567 chars. The difference of 15,035 chars is exactly `doc` (10,298) + `librarian` (4,737), which this project does not serve as MCP tools; the other 18 tools match the probe per tool to the char.

**Caveats:** Tokens are the bytes/4 estimate, not a tokenizer count. `usage.db` keeps 30 days and records MCP calls only, so counts are floors, and low use may mean "not discovered" rather than "not needed" (trap 3 of [[2026-11-26-what-does-the-tools-list-surface-cost-per-request-per-tool]]). The up-front set was observed in one session (profile claude-kat). The prompt is cached across turns, so the dollar cost per request is lower than the token count suggests; not measured here.

**For codescout:** Against HarnessTax ([[2026-12-05-harnesstax-claude-code-s-extra-cost-comes-from-tool]]), where Claude Code's first call is about 33.5K tokens, the up-front set adds about 15 % (a ratio of two estimates). Moving `memory` and `tree` out of `PIN` would save about 3.7K chars (about 0.9K tokens) per request, but the pin exists because subagents do not load deferred tools, so a change needs a subagent test first.

## Now

2026-12-06: corrected. Claude Code's own `/context` count (its table is headed "Estimated usage") gives the 10 up-front codescout tools 6,616 tokens per request, not the ~4.9K of the bytes/4 estimate in the body: JSON schemas run near 3 chars per token. Per tool: edit_file 1.3K, symbols 916, memory 835, edit_code 824, read_file 588, grep 514, search_by_description 507, tree 436, run_command 392, create_file 304. The 8 deferred tools would add 2,367. Against HarnessTax's ~33.5K-token first call, the up-front set is about 20 %, not 15 %. A captured request (llm-proxy `scripts/capture_tool_schemas.py`) confirms that the main agent and its subagents both receive the same 10 schemas. The subagent A/B on the pin: [[2026-12-06-subagent-a-b-on-the-companion-pin-pinning-memory-saves-about]].
