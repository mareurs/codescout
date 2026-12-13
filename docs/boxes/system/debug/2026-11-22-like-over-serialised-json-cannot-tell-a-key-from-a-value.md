---
kind: entry
status: current
title: LIKE over serialised JSON cannot tell a key from a value
blind_spot: json_extract needs valid JSON in input_json; a row with a truncated body returns NULL.
created: 2026-11-22
entry_kind: pitfall
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
question: How do I count tool calls that carry a parameter without counting calls whose body only mentions it?
run: json_extract(input_json, $.project) in place of input_json LIKE %"project":%
source: docs/trackers/prompt-surface-compaction-session-log.md:1809
status_since: 2026-11-22
verified_at: source text read 2026-11-23; behaviour not re-run
---

Copied from `docs/trackers/prompt-surface-compaction-session-log.md`, line 1809.

**Wrong:** count tool calls that carry a parameter with `input_json LIKE '%"project":%'`. A substring match on serialised JSON "cannot tell a key from a value": a body string that holds `"project":` matches too. The query returns a plausible number, not an error.

**Right:** `json_extract(input_json, '$.project')` is the key-level form. Where a count is load-bearing, read the rows before you publish it: `SELECT … LIMIT 10` cost one call in the case that found this.

**What showed it:** reading ten of the matched rows. The same file notes that the docstring of `scripts/probe_tool_surface.py` already warns about queries of this shape.

Not re-run on 2026-11-23: the text was read at its source, the behaviour was not tested.
