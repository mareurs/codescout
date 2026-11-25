---
kind: entry
status: open
title: '`semantic_search` is almost unused'
created: 2026-11-10
entry_kind: friction
fr: FR-16
friction_kind: discoverability
severity: med
status_since: 2026-11-10
tool: semantic_search
---

## FR-16 — `semantic_search` is almost unused

**Valid:** dated 2026-11-10

**Kind:** discoverability · **Tool:** `semantic_search` · **Severity:** med

**Status:** open

**Checked 2026-11-11, no change:** in a worktree with no index the tool answers with empty results and a hint to run `index(action="build")`, which is a correct negative result. No row shows an agent misled. Every cause of the low use is still a hypothesis.

`semantic_search` has 14 calls in the window, against 9,189 `grep` calls. 4 of the 14 returned "No index for worktree project" with a hint to run `index(action="build")` (rows 199006, 201497, 206247, 207525), all in worktree sessions. The usage data shows no `index` call after any of the four; this was not checked in full. About 4,700 of the 9,189 `grep` patterns are plain multi-word text, by a crude filter, so concept-shaped queries probably go to `grep`. The cause of the avoidance is a hypothesis. The empty result is actionable, but only if it is read.

**Detail:** [semantic-search-is-almost-unused.md](../../../trackers/frictions/semantic-search-is-almost-unused.md)

**Index row:** | FR-16 | 2026-11-11 | med | discoverability | semantic_search | open | **`semantic_search` is almost unused** — 14 calls against 9,189 `grep`; 4 of 14 hit a missing worktree index |
