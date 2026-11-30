---
kind: entry
status: open
title: 'structuredContent for every tool: a Code Mode script and the model get the same object; predict and measure what it changes'
created: 2026-11-30
entry_kind: experiment
log:
- '2026-11-30 open created codescout:4aeeff76-6307-4a32-9bea-c0cf4ee12151'
source: claude-plugins session claude-plugins-b9, measurements in claude-plugins docs/boxes/codemode/codemode (2026-11-30)
status_since: 2026-11-30
when: next
---

**What:** codescout sends each tool's `Value` (what `Tool::call` returns, src/tools/core/types.rs:1504) as MCP `structuredContent`, built once in `Tool::call_content`. Claude Code then hands that object to a Code Mode script and to the model, in place of today's text block. Try it with today's schema first, at the measured cost, and see how it works before slimming the schema.

**Measured (claude-plugins, 2026-11-30, build 2.1.332):**
- Claude Code shows `structuredContent` instead of the text, both to a REPL script (as a JSON string) and to the model in a direct call (probe MCP server, `claude -p` stream-json in ~/.claude). There is no way to keep prose for the model and give JSON to a script from the server alone.
- An `isError` result throws `McpToolError` in a script; a codescout recoverable error (`{ok:false,error,hint}`, success) reaches it as an object.
- Today a script gets an object from the JSON-form tools (run_command, errors) and a string from the `OutputForm::Text` tools (grep, symbols, tree, references, read_file, memory, call_graph, symbol_at).
- Cost, same items, compact JSON against prose: grep 5 file groups x1.12, symbols 25 top-level x2.53, tree 84 entries x1.82 (bytes, not tokens). Half of the symbols JSON is repeated keys; a node without `symbol` and with one `lines` field is x1.43, a tuple form x0.79. The default JSON-form tools get smaller (pretty to compact: grep payload 39231 to 34876 B, symbols 26304 to 15327 B).

**Prediction (confidence low to medium; nothing yet shows a script failing on prose):**
1. *Code Mode pays little of the size cost.* A script's tool result stays in a variable; the model reads only what the script returns. So the x1.1 to x2.5 cost lands on sessions without Code Mode and on scripts that return a raw result.
2. *Composition tasks over the list tools get better in Code Mode:* "every function in a file longer than 30 lines, with its reference count", "files per directory under a path", "test files that match a pattern, with their line numbers". With an object the script filters (`r.symbols.filter(s => s.end_line - s.start_line > 30)`); today it parses `L350-365` out of prose or makes one call per item. Expected: fewer failed scripts, fewer scripts per task, fewer context tokens per task, the same or better correctness.
3. *Single lookups do not change* in Code Mode (one call, the result returned as is): the same scripts, more tokens by the ratio above.
4. *Risk that eats the gain:* an agent that returns the whole object to look at it before filtering. Count that rate; if it is high, the schema slimming comes first.
5. *Sessions without Code Mode:* more tokens per list call, by the ratios above; correctness is not predicted, measure it.

**How to test:**
- A flag in a build (for example `CODESCOUT_STRUCTURED=1`) that sets `structured_content` from `val` in `call_content`; check that rmcp 1.3 has the field (not verified).
- Two MCP entries in a Code Mode profile, today's binary and the flagged one, under different server names, passed per arm.
- Haiku subagents, n=6 per arm, three composition tasks and two single lookups on a fixed checkout; a scorer for correctness; per task: scripts, failed scripts, raw-return rate, context tokens. The same tasks without Code Mode for prediction 5.
- The method and the scorer shape of the claude-plugins experiment on `$` (docs/boxes/codemode/codemode, the entry on the rule that is not shipped).

**Before adopting:** codescout-display renders today's text for the user; it would need to render the object.

**Evidence against prediction 1 (2026-11-30, two Code Mode sessions of claude-plugins, 11 and 16 MB transcripts, analysed by subagents; bytes, not tokens):** scripts passed codescout output through almost unchanged. Session b9: 163 scripts with a codescout call, median factor received-by-model / returned-to-script 1.06, byte-weighted 1.004. Session 1c: 286 such scripts, median 0.98; the filtering that happened was in the shell command (574 of 945 run_command calls carried head, sed -n, grep or jq), and the large savings came from a few probe scripts that reduced a buffer to a verdict. So in this usage Code Mode does pay the size of what codescout returns, and a larger result would reach the model. Prose forced a regex or split in 8 (b9) and 23 (1c) scripts, all on run_command stdout, none on grep or symbols content. The list tools were nearly unused (grep 14, symbols 1, tree 2, references 1 across both), because both sessions did mod testing and probes, not code exploration; they cannot test prediction 2. Reports: claude-plugins session scratchpad (temporary).

**Option to test (suggested by the operator, 2026-11-30): the format as a config of the MCP entry.** The server cannot see who calls it, but the profile can say it: in a Code Mode profile the model's only tools are REPL and Poll, so every codescout call of the main session comes from a script, and one server-level setting (an env var on the profile's codescout entry, for example JSON text for the list tools) is exact there. A profile without Code Mode keeps prose. Same binary, one switch, no caller detection; it replaces structuredContent for scripts, because JSON text reaches a script as an object and structuredContent as a string (claude-plugins fact of 2026-11-30). Cost to measure: the tokens of JSON text against prose for the list tools (symbols x2.5 compact, see the fact on cost) against the parse the scripts skip.
