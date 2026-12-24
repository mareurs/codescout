---
kind: entry
status: fixed-verified
title: 'box decisions (knowledge graph branch): a design closed as adopted or done makes every decision above it SUSPECT, over many hops'
closed: 2026-12-24
created: 2026-12-24
entry_kind: friction
friction_kind: other
log:
- '2026-12-24 inbox created codescout:e02159a1-b687-4bb0-9246-557402b06a93'
- '2026-12-24 inbox -> fixed-verified codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
session: e02159a1-b687-4bb0-9246-557402b06a93
severity: med
status_since: 2026-12-24
tool: run_command
---

**Question for the knowledge graph branch, to answer before it is installed:** is a design or plan that was closed because it was *built* (`adopted`, `done`) meant to count as an ended foundation?

**Seen** on `feat/knowledge-graph` (binary built at `7f9ec80ce`; `lifecycle/timeline/mod.rs` is the same at `f716f435f`). `ended_after` exempts a cited decision by its status, but for any other document it reads only the `closed` date. The installed version has the same rule, but it looks one level deep. The multi-hop pass makes it reach far.

**Reproduction**, three entries of one design collection where `adopted` is terminal:

```
design-a    design    adopted   closed 2026-01-20
plan-b      plan      approved  since 2026-01-05   **Rests on:** [[design-a]]
decision-c  decision  adopted   since 2026-01-25   **Rests on:** [[plan-b]]
```

- installed 0.15.0: `decision-c` is `unanchored`.
- branch: `decision-c` is `suspect`: "rests on [[plan-b]], which is suspect (rests on [[design-a]], which closed 2026-01-20)".

Nothing went stale: the design was built, and `decision-c` was made after it closed. The date that counts is the one of `plan-b`, not of the decision that is flagged.

**Cost:** in a repository with 79 decisions, the suspects go from 1 to 15 with no change in the entries; all 14 new ones rest on a design closed as `adopted` or `done`, and only 2 of them also on a superseded one. A reader stops trusting the flag, and `reaffirm` on each one hides the real cases. The spec (`2026-12-24-knowledge-graph-design.md`, `rests_on`) says suspicion spreads when the target "drifts, ends, or enters conflict", and does not say if a success status is an end. For `depends_on` the same spec calls `done`/`fixed`/`accepted`/`adopted` *satisfying*.

**Options:** use that same satisfying list here, so only `superseded`, `dropped` and `promoted` end a foundation; or let the readme of a collection say which terminal statuses end one; or keep the rule and say so in the spec and in the release note.

## Closed

Answered and fixed on feat/knowledge-graph in commit 27ad09970 (src/librarian/lifecycle/timeline/mod.rs::ended_after, docs/superpowers/specs/2026-12-24-knowledge-graph-design.md): a design, plan, or spec closed because it was built (SATISFYING_STATUSES: adopted, done, fixed, accepted, shipped, complete, completed, resolved, mitigated, validated, in-force, current — excluding promoted which is_ending handles first) is a fulfilled foundation and no longer marks downstream rests_on/implements entries SUSPECT. Only superseded, dropped, promoted, or unsatisfying/untyped closures (e.g., wontfix, legacy untyped closed bugs) end a foundation and propagate SUSPECT. Regression test added in timeline::tests::design_closed_as_adopted_or_done_does_not_end_what_rests_on_it_while_dropped_or_superseded_does.
