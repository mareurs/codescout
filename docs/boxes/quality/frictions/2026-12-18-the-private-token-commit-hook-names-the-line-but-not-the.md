---
kind: entry
status: fixing
title: The private-token commit hook names the line but not the token, so the agent guesses which word to generalize
tags:
- hooks
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 53442150-b8fe-42da-8e11-5db8672645c2
severity: low
status_since: 2026-12-18
tool: pre-commit-private-tokens
---

Fixed in d40ab601c (wave 10): scripts/pre-commit-private-tokens.py now prints the matched text in backticks, for a path and for a line, e.g. `content doc.md:1: matches private token `SecretProj``. A configured token that matched nothing is not named. Regression: test_a_refusal_names_the_token_it_matched_and_no_other. Not yet seen in an organic commit.
