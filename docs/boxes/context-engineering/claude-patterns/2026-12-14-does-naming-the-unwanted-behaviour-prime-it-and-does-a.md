---
kind: entry
status: dropped
title: Does naming the unwanted behaviour prime it, and does a dedicated-tool caveat add friction for codescout's routing laws?
closed: 2026-12-25
codescout: unverified
created: 2026-12-14
entry_kind: question
layer: policy
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-25 edited:marked_by codescout:c659121b-e67e-423d-8549-9ff0ae95ca91'
- '2026-12-25 open -> dropped codescout:c659121b-e67e-423d-8549-9ff0ae95ca91'
marked_by: operator
retrieved: 2026-12-14
source: prime-radiant-inc/serf docs/developing-evener/system-prompting.md
status_since: 2026-12-25
surface: server-instructions
---

**Valid:** dated 2026-12-14

**Quote:** "Naming an unwanted behavior activates the exact behavior it tries to suppress." The same page says: "Do not insert a" caveat of the kind "using dedicated file and search tools when they fit" into the automation and shell-one-liner bullet; its ablation tests found the caveat added friction in choosing tools, raised output tokens and led to many sequential calls where one command would do. (https://github.com/prime-radiant-inc/serf/blob/2fc71e42bace74247d1b76cef398ea9bbc471335/docs/developing-evener/system-prompting.md, read 2026-12-14.) Counter-signal: obra/superpowers#2377, where a calm rewrite of the bootstrap only tied the emphatic one over 315 sessions, 5 reps per cell ("a tie between A and B", in the author's own comment).

**Pattern:** unknown for us. The numbers are evener's, measured on evener's tools.

**What would answer it:** a micro-test per law with three arms (current, positive restatement, no text), a mechanical checker and 10 runs per arm, the no-guidance control first. Candidates: `NEVER full-read source`, `(never cat/sed/awk)`, `Who calls X → references — NOT grep`. A positive arm that only ties means keep the emphatic form. This is not a verdict.

**Source of this entry:** changelog-reader handover 2026-12-14, `codescout.md` D2.

## Closed

Closed by the operator on 2026-12-25 (the operator's decision log, entry `2026-12-25-does-naming-an-unwanted-behaviour-prime-it-the-operator`). `dropped` means "not worth another test now", not "fully answered". This question causes no prompt change and no new eval; the restore rules of A-68 and A-69 stand unchanged.

**What the measurements of 2026-12-14 and 2026-12-15 say (sonnet only):**

- **Law 3, naming did not prime:** list-after-pipe was in 19 of 20 plans without the law and in 0 of 20 with it ([[2026-12-14-a-64-iron-law-3-s-served-text-was-never-measured-c-cur-and]]). Plans, not executed calls. The arm N3 made only the last sentence positive and kept `NEVER pipe unbounded`, so it is no fully positive arm: 1 of 20. It raised background pipes to 10 of 10 on S-exact, against 4 of 10 for the served text. After the capture served that shape, the rescore counts 0 refused shapes for the served text and 1 for N3: no measured gain.
- **Law 1, no measured difference:** a forbidden whole-file read in 10 of 10 runs with the law and 9 of 10 without ([[2026-12-15-a-71-the-a-70-instrument-on-two-stimuli-where-a-whole-file]]). That ceiling cannot show priming, so priming stays undecided here. The law is not served since A-68.
- **Extra calls from a routing rule: possible, not measured.** The first part was planned as one captured pipeline in 17 of 20 plans without law 3 and in 4 of 20 with it. These are planned shapes, not counted calls, and nearly all plans without the law also held a shape that loses output.

**Not tested:** `Who calls X → references — NOT grep` (still served), `(never cat/sed/awk)` (no longer served; no arm ran with it), and a fully positive restatement of any law. No failure was observed that a new text would repair, and nobody looked for one. If one shows up, a new audit in `codescout/prompt-hamsa` starts with the arm without the text.
