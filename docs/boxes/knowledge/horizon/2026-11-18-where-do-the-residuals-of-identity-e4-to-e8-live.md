---
kind: entry
status: dropped
title: Where do the residuals of identity E4 to E8 live
closed: 2026-12-20
created: 2026-11-18
entry_kind: question
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-12-20 open -> dropped codescout:f15b9203-02f0-428e-ac81-156fa0824b45'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-12-20
when: now
---

**Question for the operator:** does the identity line (plans E4 to E8) file its open items in the stream `residuals`, or does it keep them apart?

**What exists (read 2026-11-18):**

- The `direction` field of `residuals` has four values: `collections`, `box`, `code-mode` and `memory-and-surface`. None covers the identity line.
- The open items of that line live in the execution-state documents under `docs/research/`, in the memory `artifact-identity-state`, and in SDD ledgers under `.superpowers/sdd/`. Those ledgers are git-ignored, and one inside a worktree is lost with the worktree unless someone copies it first.
- The purpose of `residuals` is that the evaluation of the whole refactoring has one place for its data.

**Why it matters now:** plan E4c is where the lines meet. On the branch `integration/identity-e4-e8-20261117`, `src/cli/mod.rs:85` sets `ctx.derived = DerivedSource::Absent` for the context of the CLI. So a verb reads the old catalog until E4c, while the MCP server already reads the derived index. Not traced: that `src/cli/call.rs` builds its context at that line.

**Answers and what each costs:**

- **Add a value `identity` to the field.** Cost: one edit of the readme by the owner of `residuals`, and the identity session files its open items with `codescout box residuals add`.
- **Keep them apart.** Cost: the evaluation reads two places, and the SDD ledgers stay the only copy of some rulings.

**Who decides with the operator:** the session that owns `residuals` (`305b2f32`) and the identity session (`71d13fb6`, named `codescout-1f` on 2026-11-17).

## Closed

Operator decision, 2026-12-20: dropped. The identity series ended (E8-5 deleted the catalog; E8-8 landed on experiments on 2026-12-07), so the split between the CLI and the MCP server that made this urgent is gone. residuals gets no identity direction. The series' open items are six minors, (a) to (f), in the NEXT list of the E8-8 paragraph of runtime/work-streams 2026-12-13-artifact-identity-redesign, and stay there. Decision filed in the overseer repository: overseer/design 2026-12-20-the-identity-series-e4-to-e8-gets-no-residuals-direction-its (commit bc33d36e068c).
