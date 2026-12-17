---
kind: entry
status: not-a-friction
title: '`semantic_search` is almost unused'
closed: 2026-12-17
created: 2026-11-10
entry_kind: friction
fr: FR-16
friction_kind: discoverability
log:
- '2026-12-17 open -> not-a-friction codescout:post-release-d16'
severity: med
status_since: 2026-12-17
tool: semantic_search
---

## FR-16 — `semantic_search` is almost unused

**Valid:** dated 2026-11-10

**Kind:** discoverability · **Tool:** `semantic_search` · **Severity:** med

**Status:** open

**Checked 2026-11-11, no change:** in a worktree with no index the tool answers with empty results and a hint to run `index(action="build")`, which is a correct negative result. No row shows an agent misled. Every cause of the low use is still a hypothesis.

`semantic_search` has 14 calls in the window, against 9,189 `grep` calls. 4 of the 14 returned "No index for worktree project" with a hint to run `index(action="build")` (rows 199006, 201497, 206247, 207525), all in worktree sessions. The usage data shows no `index` call after any of the four; this was not checked in full. About 4,700 of the 9,189 `grep` patterns are plain multi-word text, by a crude filter, so concept-shaped queries probably go to `grep`. The cause of the avoidance is a hypothesis. The empty result is actionable, but only if it is read.

**Checked 2026-11-26, the hypothesis "concept queries go to `grep`" is weak.** Corpus: `.codescout/usage.db`, table `tool_calls`. Window: 2026-11-05 to 2026-11-26 UTC (21 days). `semantic_search`: 42 calls, 1 of them by a subagent. `grep`: 26,396 calls, 6,639 by subagents. `grep` patterns with a space and no regex metacharacter (`json_extract(input_json,'$.pattern') like '% %' and not glob '*[|()\[*+?^$]*' and not glob '*\\*'`): 2,725 (10%), 556 by subagents. A random sample of 14 of them: 9 declarations (`fn dump_all`, `pub enum Reference`, `const MIS_ESCAPED`) and 5 literal phrases from documents (`Accepted keys`, `How to decide`). Concept-shaped misroutes are below about 3% of `grep` calls; the sample is small and the filter is crude. The SubagentStart hook names `semantic_search` for concepts since 2026-11-23 (claude-plugins `f440129`), so its effect is not measurable yet. **Next:** re-measure on 2026-12-07 with the same queries. The grep-chain recipe: [[2026-11-25-after-a-grep-which-call-comes-next-and-does-it-read-the-same]]. A reminder on that date needs the idea in [[2026-11-25-a-notification-at-a-set-time-an-entry-says-when-to-tell-us]].

**Re-measured 2026-12-17** (`.codescout/usage.db`, table `tool_calls`, window 2026-11-26 to 2026-12-17 UTC, 21 days, read-only SQL by `tool_name`). `semantic_search`: 78 calls, 0 by subagents. `search_by_description`, the tool of that name in the tool list today: 599 calls, 285 by subagents. `grep`: 15,418 calls, 4,859 by subagents. The two search tools together are 4.4% of the `grep` calls, against 0.16% in the window of the 2026-11-26 check (42 of 26,396). Calls of both names per `strftime('%Y-%W')` week, weeks 46 to 50: 27, 95, 23, 51, 521; week 50 is not over. On 2026-12-14 and 2026-12-15 `search_by_description` had 427 and 92 calls, 519 of the 599 (87%); one session made 221 of them. On 2026-12-16 and 2026-12-17 it had 2 and 0 calls, against 174 and 175 `grep` calls. So the 4.4% is a burst, not a trend: outside those two days `search_by_description` is 80 calls over 12,531 `grep` calls (0.6%). No row of the window was read for misrouting.

**Detail:** [[semantic-search-is-almost-unused]]

**Index row:** | FR-16 | 2026-11-11 | med | discoverability | semantic_search | open | **`semantic_search` is almost unused** — 14 calls against 9,189 `grep`; 4 of 14 hit a missing worktree index |

## Closed

Not a friction by the readme: count is not friction, and no checked row shows an agent misled. The 2026-11-11 check found the empty-index answer correct, and the 2026-11-26 check found the hypothesis that concept queries go to `grep` weak (about 3% or less of `grep` calls). The 2026-12-17 re-measure found a burst on 2026-12-14 and 2026-12-15, not a trend: outside those two days `search_by_description` is 0.6% of `grep` calls (window 2026-11-26 to 2026-12-17 UTC, `usage.db` `tool_calls`). Use is still low; the verdict rests on the rule that count is not friction.
