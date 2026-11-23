---
kind: entry
status: done
title: 'Two timeline rules wait for an operator call: a citation of an already-superseded decision, and a residuals decision that cannot be dropped'
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open -> done codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-23
---

**Open.** Questions for the operator, with what each answer costs.

- **A decision created while citing a decision that had already left force is never flagged.** Reason 2 counts only endings after the citer's `status_since`. If flagged at creation, `supersede` of a cited decision would have to re-confirm every citer; if not, a decision can rest on a dead one without a mark. Today the second holds.
- **The `residuals` readme has no `dropped` status.** A residuals decision can leave force only by supersession (`wontfix` keeps it in force). Adding `dropped: terminal` to `docs/trackers/streams/residuals/readme.md` lets the operator withdraw a decision with no successor; the readme body is 1,832 bytes, so the line fits under the 2,000-byte budget.

## Closed

Decided by the operator on 2026-11-23. M9: the residuals readme now declares dropped (terminal) (frontmatter statuses map and one sentence of the Statuses section; body 1,910 of 2,000 bytes), so a decision can be withdrawn without a successor, as in the adr, debug, horizon, runtime and work-streams boxes; see the commit that adds dropped to docs/trackers/streams/residuals/readme.md. M6: no change. A decision that rests on an already-superseded decision gets no mark, because reason 2 counts only endings after the citer status_since. Revisit with the suspect-rate reading of about 2026-12-06: if citers of dead decisions turn up in that reading, add an advisory finding to check, not a suspect mark; the population today is small (4 decisions in residuals, 17 in adr).
