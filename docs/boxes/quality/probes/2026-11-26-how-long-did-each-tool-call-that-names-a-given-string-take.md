---
kind: entry
status: live
title: How long did each tool call that names a given string take, from one session transcript?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- tool-usage
---

**Measures:** **How long each tool call that names a given string took, from one session transcript.** For each `tool_use` whose input contains the needle, it prints the seconds from that block's timestamp to the timestamp of its `tool_result`, with the tool name and the first 100 characters of the input

**Run:** `codescout py <attached script> TRANSCRIPT.jsonl NEEDLE`; `--help` states the blind spots

**Know before you run it:** **The figure is the gap between two transcript lines, not the tool's own run time**: it includes a permission prompt and any wait in a queue. Checked once on 2026-11-18: a call that ran `sleep 50` showed 50.9 s, so about 1 s of harness overhead rides on every figure. **Not checked: calls sent in parallel in one message**; their results may share one end time. The needle matches anywhere in the input, so a later call that quotes it is listed too (the check above listed its own re-runs). A call whose result is in another file prints nothing, and a missing line is not a zero. It reads one transcript; for many sessions use `docs/boxes/quality/probes/files/2026-11-26-what-did-agents-do-with-native-read-grep-glob-write-edit-and/probe-native-tool-usage.py`
