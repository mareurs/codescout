---
kind: entry
status: done
title: 'forward-test: I read a search buffer envelope as empty because my regex knew one format'
closed: 2026-12-24
created: 2026-12-15
entry_kind: friction
log:
- '2026-12-15 open created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** I told the operator that a `search_by_description` buffer envelope shows no paths. My regex looked for `"file_path"`; the envelope's `summary` lists the first results as `path:lines  snippet` lines. An agent in the run had read `project.rs:615-640` straight from that summary. The reviewer's reading of the stream, and one printed envelope, showed it.

**What I did:** counted both formats and said so in the next answer. The numbers in the measurement entry come from the funnel, which searches the whole result text, so they were not affected.

**Worth keeping:** a "shows nothing" claim about a tool output rests on one parser; print one raw example of the output before saying it. This is the lesson about negative claims that rest on a grep.

## Closed

Learned: the rule or the fact is written where the evidence points. Law: run a positive control on your own parser.

Evidence: docs/boxes/knowledge/laws/a-predicate-supplied-from-memory-fails-silently-run-a.md
