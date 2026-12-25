---
kind: entry
status: done
title: Archiving N files creates doc-ref drift that Phase 5 does not repair, and no index exists to drift against
closed: 2026-12-25
created: 2026-08-16
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-5 — Archiving N files creates doc-ref drift that Phase 5 does not repair, and no index exists to drift against

**Kind:** proposal · **Sweep:** 2026-08-16 · **Status:** open

Two gaps, both surfaced by this sweep's volume (24 moves vs. the inaugural sweep's 4):

**1. Phase 5 heals catalog edges but not prose.** The skill mandates
`link_scan(write=true)` after any move, and it did its job (83 edges added). But markdown
citations are not catalog edges: the 24 moves broke **8 path references in 7 live surfaces**,
including `docs/TAXONOMY.md`, `src/prompts/README.md` (twice), and an open bug file. None of
them were caught by `link_scan`; all were caught by a scoped `audit_doc_refs` run on a hunch.
At 4 moves this is invisible; at 24 it is not. **Proposal:** add a Phase-5 step — after the
moves, grep the moved basenames across live surfaces and repoint, then verify with a scoped
`audit_doc_refs` (0 high findings as the gate). This sweep did it manually; it should not
depend on the operator thinking of it.

**2. There is no whole-corpus tracker index.** There is no `README` under `docs/trackers/`, so
D1 can only diff `docs/TAXONOMY.md`'s 11 prefix-owning rows against disk — 11 of 62 live
trackers, 18% coverage. D1 reported 0 findings, which is true and nearly meaningless. The
remaining 51 files were discoverable only via `git ls-files` and the catalog. **Proposal:**
either bootstrap a cluster index and let D1 earn its keep, or record explicitly that this
project runs D1 at prefix-scope so future sweeps stop reading "D1: 0" as corpus-wide health.

## Closed

step 5c repairs the prose citations; a project with no index runs the thin sweep without D1

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/references/d10-distill.md:81
