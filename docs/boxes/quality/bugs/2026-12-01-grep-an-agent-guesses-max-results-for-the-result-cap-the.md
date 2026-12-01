---
kind: entry
status: open
title: 'grep: an agent guesses max_results for the result cap; the declared parameter is limit, and max_results is an internal OutputGuard field'
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:anonymous'
status_since: 2026-12-01
anchors:
- src/tools/grep.rs sha256:cbc61f373edd988cfa95a50cd8faaabd14fb13f7aeed2c246b0613618bd4f30b
---

**Summary:** An agent that wants to cap `grep` results guesses the parameter name `max_results`. The tool declares `limit`. `max_results` exists only as an internal field of `OutputGuard` (`src/tools/output.rs`), so the guess is natural for anyone who reads the source or the output summaries. Severity is low: the call was refused and one retry fixed it. It costs a turn.

**Symptom** (verbatim, from a Code Mode call of `mcp__codescout__grep` with `max_results`):

```
McpToolError: Not sent: mcp__codescout__grep does not declare `max_results`. A server can drop an argument it does not declare and answer with that parameter's default instead. It takes: pattern, path, limit, context_lines, ignore_case, whole_word, glob, include_hidden, mode, time_budget_ms, workspace.
```

**Reproduction:** At `43e9832ba`, call `grep` with `{pattern: "x", mode: "content", max_results: 5}` from a Code Mode script.

**Root cause:** Not established. This refusal text is written by the Code Mode harness, not by codescout: the harness compares the call with the declared schema before it sends the call. Two facts are verified. `grep` declares `limit` and no `max_results`. `OutputGuard.max_results` is an internal field (`src/tools/output.rs`). Not verified: what codescout does with an undeclared argument when a client without that check sends it (see IC-15, accepted parameter silently dropped).

**Evidence:** The error text above, from the session of 2026-12-01. `grep -n max_results src/tools` shows 33 matches in 8 files and none of them is an input parameter.

**Fix:** Open. Two candidates. (1) Accept `max_results` as an alias of `limit` and say so in one line (IRON LAW 6: lenient). (2) Leave the name and make the schema description of `limit` say "cap on results". Decide after the unverified item below.

**Tests added:** None.

**Resume:** Send `grep` an undeclared argument through a client that has no schema check, and record whether the argument is dropped, refused or understood. Then choose the fix. If the refusal is only the harness's, file the Code Mode part in the Code Mode place and narrow this entry.
