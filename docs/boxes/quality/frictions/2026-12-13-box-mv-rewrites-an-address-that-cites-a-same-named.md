---
kind: entry
status: duplicate
title: box mv rewrites an address that cites a same-named collection of another repository
closed: 2026-12-18
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 475155e2-5664-42bc-ae5e-c201e7800a13
severity: low
status_since: 2026-12-18
tool: box mv
---

**What happened (2026-12-13):** `codescout box mv context-engineering/architecture context-engineering/composition` listed `docs/boxes/quality/bugs/2026-12-13-design-question-check-judges-an-anchor-against-the-working.md` (2 citations) and `docs/superpowers/specs/2026-12-13-context-map-box-design.md` (1 citation) as rewrites. Both name `context-engineering/architecture` of the external consumer repository ("external consumer repository", "The external consumer repository solved this with a box, `context-engineering/architecture`"), not the collection of this repository. `--apply` rewrote them; I restored both from HEAD by hand and committed without them (ece10d4d6).

**Why it matters:** the dry run showed it only as a count per file. An agent that trusts the printed commit line commits wrong citations into another repository's history.

**Triage 2026-12-17 (not fixed):** the rewrite of an address lives in `rewrite_body` and `Rewriter` in src/librarian/lifecycle/relayout.rs, shared with other callers. A signal that a line names another repository (a `<repo>:` prefix, or the word repository near the address) is a text heuristic. A wrong guess leaves a real citation unrewritten, so the choice of signal is a design decision for the owner. A cheaper first step is to print the line a dry run would rewrite.

**What would help:** a rewrite that names a place outside this repository is listed `by hand`, not rewritten. A qualified citation (`external consumer:` or a sentence that names the external consumer repository) is the signal; at least the dry run could print the line it would rewrite, so the agent sees the context.


## Evidence (auto)

- row 583696 · call:doc · - · 2026-12-13 20:11:42.102 · `id`: no committed or working-tree document of this checkout has the key `tracking`; doc(action="find") lists the keys
- row 583450 · call:box templates/open · - · 2026-12-13 19:49:40.346 · exit code 2: no collection "templates" has a readme under docs/boxes/<box>/; pass the address or the name of an existing collection, as `codescout box` lists them
- row 583442 · call:doc · - · 2026-12-13 19:49:39.109 · `id`: no committed or working-tree document of this checkout has the key `iron-law-run-command`; doc(action="find") lists the keys

## Closed

Defect filed as quality/bugs 2026-12-18-box-mv-rewrites-an-address-that-cites-a-same-named; the bug tracks the fix and its re-measure.
