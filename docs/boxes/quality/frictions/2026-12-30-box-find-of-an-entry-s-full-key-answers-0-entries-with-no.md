---
kind: entry
status: inbox
title: box find of an entry's full key answers 0 entries with no hint to use show
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:8491fcde-c652-421f-9725-d4974191e98d'
session: 8491fcde-c652-421f-9725-d4974191e98d
severity: low
status_since: 2026-12-30
tool: box find
---

**What happened:** an agent was given an entry key to cite and checked it with `codescout box find <key>`, also with `--all`. The answer was "0 of N entries", so the agent reported that the entry did not exist. `codescout box show <key>` found it, and `find` with words from the title found it.

**Cause:** `find` matches title and body only (its help says so); a key is neither.

**Cost:** one wrong claim to another session, one correction.

**Fix idea:** when the text equals an entry key, return that entry, or say "that is the key of an entry: box show <key>".
