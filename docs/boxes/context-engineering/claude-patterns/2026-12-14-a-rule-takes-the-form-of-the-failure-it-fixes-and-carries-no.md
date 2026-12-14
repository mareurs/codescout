---
kind: entry
status: open
title: A rule takes the form of the failure it fixes, and carries no nuance clause
codescout: partial
created: 2026-12-14
entry_kind: pattern
layer: policy
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
retrieved: 2026-12-14
source: superpowers/writing-skills
status_since: 2026-12-14
surface: guide
---

**Valid:** dated 2026-12-14

**Quote:** "Before writing guidance, classify the baseline failure." Then, as rules for the chosen form: "No nuance clauses." and "Exemption clauses don't scope." (https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/writing-skills/SKILL.md, section "Match the Form to the Failure"; read 2026-12-14.) The page says a qualifier such as "Don't X unless it matters" reopens the negotiation, and that a carve-out still suppresses what it carves out.

**Pattern:** the failure type picks the form. A discipline failure takes a prohibition with its rationale. A wrong output shape takes a positive recipe. An omitted element takes a required slot. A condition-dependent behaviour takes a conditional on an observable predicate. A genuine exception becomes its own conditional, not a clause inside the rule. This is a heuristic from a team that tests its wording, not a measured law for our prompts.

**codescout:** partial. Iron Laws 1-3 use one form, `NEVER X → Y` (`tests/fixtures/prompt_surfaces/server_instructions.md:5-10`). Our own measurements agree: [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative]] (imperative alone 100%, conditional guard 60%); [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and]] (an informational clause, 8/10 still failed); A-41 (an exemption, "OK: bounded LHS; one fg pipeline", gave 9/10 refused shapes). Law 1 carries an exemption ("Line-range read_file is right for imports/glue"): see the audit filed from this handover. Law 3 has no exemption; [[2026-12-14-a-64-iron-law-3-s-served-text-was-never-measured-c-cur-and]] measured it.

**Source of this entry:** changelog-reader handover 2026-12-14, `codescout.md` D1. Placement in claude-patterns is open: skill-authoring text is not a Claude surface (handover question 1).
