---
anchors:
- src/tools/symbol/symbols.rs#Symbols/input_schema sha256:0df28d8537b89229e375526ade0a019de5589967f592ab250504c1d021893c4f
---

# A `symbols` name search states what its path costs

Date: 2026-12-14. Entry: CAP-19, step 1 (`docs/trackers/capability-proposals.md`). Size: a small change.

## Intent and why

A `symbols` name search is fast on a file and slow without a file. The agent cannot see this
before it calls. A call with no path takes a median of 3 to 8 s. The same search on a file takes
about 30 ms. The agent can choose the cheap form only if the schema says so where it picks the
path. CAP-19 asks for the cost next to the benefit, as a measured number, so the agent weighs the
call and is not forbidden to make it.

## Decided

- Scope: `symbols` only. `references` waits: its number rests on 45 calls and the bug that holds
  it closes at about 100 (CAP-19, substrate check). Other tools are out of this step.
- Place: the `description` of the `path` parameter in the `symbols` input schema
  (`src/tools/symbol/symbols.rs`), because the agent reads it when it decides what path to give.
  The tool `description()` stays as it is.
- Form: a fixed number with a unit, as medians, plus what the slow form buys. The number is not
  read from `usage.db` at run time.
- Text (the agent-facing text states the present only, without a date):
  `File, directory, or glob. Without a name argument, returns an overview of that path. With a
  name, a search takes about 30 ms on a file, 0.5 to 5 s on a directory, 3 to 8 s with no path
  (medians); leave the path out only when the file is unknown.`

## Measured, 2026-12-14

Source: `tool-cost.py` of the recipe `system/recipes` (client `claude-code`, 30 days to
2026-12-14, 198613 rows). Medians of `latency_ms` for `symbols` name searches:

| Mode | n | p50 |
|---|---|---|
| file, with body | 7660 | 25 ms |
| file, no body | 469 | 36 ms |
| directory, with body | 311 | 490 ms |
| directory, no body | 66 | 4991 ms |
| no path, with body | 771 | 8397 ms |
| no path, no body | 196 | 3065 ms |

So the ranges in the text are the lowest and highest median of each row group. The directory
range is wide because a directory search with a body and one without differ by a factor of 10;
the text gives the range and does not claim one number. Baseline share: 1344 of 12798 `symbols`
calls (10.5%) search a directory or the whole workspace by name.

## Goals

- An agent that reads the schema knows that a file path is cheap and no path is not.
- The sentence survives a later byte trim: a test fails if the cost is trimmed away.

## Non-goals

- No cost for `references`, `librarian reindex`, `get_guide` or `workspace status`.
- No run-time reading of `usage.db`, no new column, no new tool.
- No change to the speed of the search. The causes are filed as bugs.

## Anti-goals

- The agent stops searching with no path where that is the right call.
- The stated cost drifts from the measurement and nobody sees it.

## Constraints

- IRON LAW 4, token economy: the sentence adds about 150 characters to every `tools/list`. The
  surface has 505 characters of headroom (20495 of 21000, `tool_surface_report_lengths`). The
  budget is not raised (`src/prompts/README.md`, § The tool-surface budget).
- The sentence names no tool the agent cannot call and no history.

## Approaches

1. The `description()` of the tool. Read when the agent picks the tool, not when it picks the
   path. Rejected.
2. The `description` of the `path` parameter. Read at the point of the decision. Same cost in
   bytes as 1. **Chosen** (operator, 2026-12-14).
3. A line in the answer of a slow call. Costs nothing per request, but the agent learns the cost
   after it paid. Rejected: it does not let the agent weigh the call.

## What is left to the builder

- Add the sentence to the `path` property of `Symbols::input_schema` and keep the budget test
  green.
- Add a test that fails when the sentence is trimmed (it names a unit in ms and in s, and the words
  `no path`). Show the test failing before the change.
- File a falsifier entry in `runtime/residuals`: 30 days after the release, re-run the recipe.
  The ranges stay if the medians sit inside them. Compare the share of the baseline above.
  Blind spot: the share can move for other reasons than this sentence.
- Update CAP-19 through the librarian: the status, the directory figures of today, and the open
  questions that this step answers (1, 2).
- Release is a separate step (`./scripts/rb.sh` only when the operator says so).
