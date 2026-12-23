---
kind: entry
status: fixed-verified
title: The private-token commit hook names the line but not the token, so the agent guesses which word to generalize
tags:
- hooks
closed: 2026-12-23
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-23 fixing -> fixed-verified codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
session: 53442150-b8fe-42da-8e11-5db8672645c2
severity: low
status_since: 2026-12-23
tool: pre-commit-private-tokens
---

Fixed in d40ab601c (wave 10): scripts/pre-commit-private-tokens.py now prints the matched text in backticks, for a path and for a line, e.g. `content doc.md:1: matches private token `SecretProj``. A configured token that matched nothing is not named. Regression: test_a_refusal_names_the_token_it_matched_and_no_other. Not yet seen in an organic commit.

## Closed

Seen in an organic commit, 2026-12-23 21:50:54 UTC (`.codescout/usage.db`, `run_command` row, session 9bb52739, exit 1): the refusal of `git commit` printed `content <path>:41: matches private token` followed by the token itself. The same commit command exited 0 at 21:51:48. Fix d40ab601c.
