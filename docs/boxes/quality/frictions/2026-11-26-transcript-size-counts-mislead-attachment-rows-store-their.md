---
kind: entry
status: inbox
title: 'Transcript size counts mislead: attachment rows store their text twice and api-request rows copy the whole prompt'
tags:
- measurement
- transcripts
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-26
tool: transcript analysis
---

**What happened:** I first reported the invoked_skills attachment as 191 KB. The row stores the skills under `attachment` and again under `rendered`: the real size is about 95 KB. A line-dedup over the compaction window first found 94,750 redundant chars; 95 percent came from `api-request-blob` / `api-request-shape` rows, which are logging copies and not model context. After excluding them the figure was 1,372.

**Second trap:** hook_success rows keep stdout (`stdout` key) with an empty `rendered`; the model-visible text is in `hook_additional_context`. A line match on JSON-escaped stdout finds nothing.

**Third trap:** a subagent reported "0 of 47 payload reads" because I gave it a 40-row window; the reads occur 47 to 58 rows later. Two subagent counts also overlap, because one session id lives in several profile directories.

**Worth keeping:** for any context-size claim, count the `rendered` side, exclude api-request-* rows, and state the window; add this to docs/PROBES.md.
