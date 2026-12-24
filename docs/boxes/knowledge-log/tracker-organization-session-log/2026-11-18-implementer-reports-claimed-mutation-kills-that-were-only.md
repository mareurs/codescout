---
kind: entry
status: done
title: Implementer reports claimed mutation kills that were only reasoned, and one claim was false
closed: 2026-12-24
created: 2026-11-18
entry_kind: friction
log:
- '2026-12-24 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

## F-10 — Implementer reports claimed mutation kills that were only reasoned, and one claim was false

**Valid:** dated 2026-11-18

**Observed:** three implementer reports stated test-to-mutation results that were reasoned from the code, not run. Task 5's report said its race test kills the `read-tree HEAD` mutation: the reviewer showed it does not (the mutation is benign because the pre-check and post-check still catch the move). Task 6's fix report said the exit-code arm swap and the archived-filter restore were "killed by reasoning". The wave-1 report said its new tests had no RED run. The briefs asked for "which test kills which mutation", and the implementers answered with the map, not with a run.

**Cost:** none that reached the branch, because the task reviewers and the re-reviewers checked the claims. A claim like that, taken at its word, tells the controller a test is load-bearing when it is not.

**Cause (read, not tested):** the brief said "name the mutation"; it did not say "run it and paste the failing line, or write `reasoned, not run`". In the wave-1 brief, where it did say "run REAL mutations for [[test-escape-hardening:I-1]] and [[test-escape-hardening:I-2]]", both ran and both were caught.

**Rests on:** the reports `task-5-report.md`, `task-6-report.md` and `fix-wave-report.md` of the plan's workspace (removed with the worktree); the re-review of Task 5 (`a71907b87073fb541`) that found the false claim.

**Index row:** | F-10 | 2026-11-18 | low | process-gap | open | **Implementer reports claimed mutation kills that were only reasoned** — the brief said "name the mutation", not "run it or write `reasoned, not run`"; where it said "run REAL mutations" both ran and were caught |

## Closed

Swept 2026-12-24: real mutation runs via `./scripts/mutation-probe.sh` are covered by `docs/conventions/testing-discipline.md`, [[test-design-discipline-executed-is-not-tested]], and [[a-one-shot-evaluation-owes-a-run-contract]].
