# Haiku forward test, v2: plans without code literals

Date: 2026-12-15. Status: approved to start by the operator's proxy (Broca) after the v1 result.
Extends [the v1 design](2026-12-14-haiku-forward-test-design.md); everything not stated here is as in v1.

## Why

In v1 the plan text carried exact names (`resolve_target`, `--profile`, `doc_over_mcp`, `usage.db`). 39 of 54 first
navigation calls used a token copied from the plan, and grep reached the file as often as search did. The two arms
did not differ. v1 therefore could not show what search is for: finding code from a description when the agent has
no name to grep. v2 removes the names.

## Change

Only the plan text changes. Same 9 cases, same pinned trees and indexes, same prompt, same arms (S, G), same
3 repetitions, same funnel, same blind grade rubric.

**Plan text.** An Opus writer gets the friction text with the truth file names withheld and writes 6 steps in plain
prose: behaviour, never names. A plan is rejected by a script when it holds any code literal: a backtick, a path or
file name (`a.rs`, `gate.sh`, `usage.db`), a `snake_case` word, a `CamelCase` word, a `::` path, a `--flag`, a quoted
string. One rewrite is allowed; a case that still fails is dropped and reported. Plans are hashed before any run.

**Comparison.** Per case and arm against v1, with these questions fixed now:
1. Does the share of S runs that call `search_by_description` rise from v1 (8 of 27, and 10 of 27 in the proxy series)?
2. Does the blind mean grade of S differ from G? v1: 1.52 against 1.56, with 4 of 9 cases at ceiling.
3. Does the first navigation call of G still start with a token from the plan (v1: 39 of 54 overall)? In v2 it cannot, by construction; the
   figure to read is what G does instead.

## Limits (stated before the run)

- Prose is also harder for the writer: a plan without names may lose the wrong claim. The blind grader reads the
  friction text, so a plan whose wrong step became vague will show as a low grade in both arms.
- 9 cases, one model, 3 repetitions. Counts and Wilson intervals only; no significance test.
- A difference in v2 does not say how often real plans lack names.
