---
kind: entry
status: inbox
title: box X show KEY costs about 0.9 s of CPU, while box X list --all --full with every body costs about 0.1 s
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:fa612236-1abb-479c-8c03-015abbe31113'
session: fa612236-1abb-479c-8c03-015abbe31113
severity: low
status_since: 2026-12-25
tool: run_command
---

**Measured 2026-12-26, warm, in a repository with 39 collections and about 930 live entries (user + sys CPU):**

- `codescout box <collection> show <key> --json`: 0.90 to 0.95 s, three runs in a row, for a 4 KB answer.
- `codescout box <collection> list --all --full --json` on the same collection: 0.12 s for 724 KB with every body.
- `codescout box --json`: 1.3 to 1.7 s. `codescout box find <word> --all --json`: 0.6 to 1.2 s.

**Why it matters:** a program that reads entries one by one pays about 8 times the price of the whole collection for each entry.

**Not known:** where `show` spends the time. Its answer holds `edges`, which the list does not; whether they are the cost was not measured.
