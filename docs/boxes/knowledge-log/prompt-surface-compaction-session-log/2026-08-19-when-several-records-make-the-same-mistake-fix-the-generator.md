---
kind: entry
status: done
title: When several records make the same mistake, fix the generator — the records were obeying it
closed: 2026-08-19
created: 2026-08-19
entry_kind: win
status_since: 2026-08-19
archived: 2026-12-01
---

## W-5 — When several records make the same mistake, fix the generator — the records were obeying it

**Observed:** 2026-08-19, repairing three bug files that sat unarchived waiting on a
master-side SHA a fast-forward promotion would never mint.

**Pattern:** When N records share a defect, **read the surface that told them to do it
before repairing any of them.** Repairing the instances leaves the generator running; the
next author reproduces the defect faithfully, and the repair looks like carelessness on
their part rather than a working instruction.

**Counterfactual:** I had already caveated the three files and was about to move on. Marius
said *"lets fix taxonomy first"*, and the generator was there in two places:

- `docs/issues/_TEMPLATE.md` **contradicted itself** — its comment block carried the correct
  cherry-pick/fast-forward table, while its `## Fix` section, the prose an author actually
  reads *while writing that section*, said unconditionally to "list **master-side** commit
  SHAs".
- `docs/TAXONOMY.md`'s BUG row said the same thing with **no condition at all**.

The three authors were not careless. They read the instruction and followed it. Repairing
only the three files would have left both surfaces teaching the same thing to the next
author, and this session's other measurement says nothing re-reads a bug file once written.

The sweep found more than expected: **six** live instruction surfaces carried the rule
(`CLAUDE.md`, `docs/RELEASE.md`, `docs/TAXONOMY.md`, `_TEMPLATE.md`, the
`tracker-conventions` guide, and memory `gotchas`, which `RELEASE.md` names as the rule's
concise home). Two leaks appeared *inside my own edits*: a RELEASE.md code block left
contradicting the paragraph I had just rewritten above it, and a TAXONOMY section
(`## SHA-citation rule`) I had never opened, which taught the old rule and cited a CLAUDE.md
heading I had renamed forty minutes earlier — which then broke two further live citations.

**Confirming data points:**

1. This session — 3 instances, 6 generator surfaces, 2 self-inflicted leaks during the
   sweep itself.
2. `docs/trackers/reconnaissance-patterns.md`'s standing law that a declared consolidation
   leaks at call sites nobody swept: *declaring the law is cheap, the whole-tree sweep is
   the actual work, and the sweep is what gets skipped.* Same shape, arriving from the
   documentation side rather than the code side.

**Impact:** high — instance-repair on a live generator has a *negative* half-life: the pile
regrows while the repair makes it look handled.

**Promote-when:** a third instance where repairing records without repairing their source
document would have regenerated the defect. At 3, promote to `CLAUDE.md` as: *before
repairing N records that share a defect, find and fix the surface that instructed them —
then sweep every surface carrying the same rule, including the memories.*

**Status:** validated — 2 datapoints, one of them this session's own edit leaking twice
while sweeping for exactly this failure mode.

**Index row:** | W-5 | 2026-08-19 | high | When N records share a defect, fix the surface that instructed them before repairing any of them | Would have caveated 3 bug files while leaving 6 live instruction surfaces teaching the same rule to the next author | validated |
