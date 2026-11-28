---
kind: entry
status: settled
title: 'PV-60: Closed: retrieval exposure confirmed, remediated and verified'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-60
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** CLOSED — retrieval exposure confirmed, remediated and verified
**Detail:** F-2 fixed the MEASUREMENT consequence of the probe writing into the repo it measured (its own walker indexing its own output). The RETRIEVAL consequence was never checked, and it is the one route where the data reaches a context with no decision behind it: codescout indexes this project through a separate pipeline with its own exclusion rules, so `semantic_search` over the repo returned client-derived identifiers from `scratch/` to any session working here. CONFIRMED EMPIRICALLY 2026-08-04: all six results for a probe-specific query came from `scratch/provenance-probe/*.py`, and the index reported file_count 1383 — exactly the count the probe's own walker produced WITH scratch included (1372 without). Note codescout behaved correctly throughout: its indexer respects `.gitignore` (pinned by `check_index_scope_respects_gitignore`), and `scratch/` simply was not ignored. The defect was the output location, not the indexer. Remediation: `/scratch/` gitignored in 25d3399b, then a forced reindex. SUB-QUESTION RESOLVED: a forced rebuild DOES evict files that have left scope — `files_deleted: 594`, file_count 1383 -> 1346, chunk_count 38983 -> 38389. Verified empirically: probe-specific queries that previously returned six `scratch/provenance-probe/*.py` hits now return only `src/`. NOTE ON METHOD — a mid-flight query gave a false all-clear because ranking shifts while chunks are re-embedded; a second query still returned scratch content. Do not read an index as clean until `indexing.status == done`. Proportionality: nothing left the machine, staging caught it before any commit, private working tree. A residual to close, not an incident. CONTEXT ON PROPORTIONALITY: client project NAMES already appear in 39 tracked files of this repo (usage-reports, archived bug files) from earlier analysis work, so the scratch exposure added extracted symbol VOCABULARIES on top of pre-existing project-name references rather than introducing the first instance. Does not change the action taken. STRUCTURAL FIX APPLIED (not just recorded): gitignore closed the COMMIT path and the INDEX path, but left ~19MB on disk inside the repo — still exposed to `git add -f`, to backup/sync of the working tree, and to any tooling that does not consult .gitignore. Per [[reconnaissance-patterns:R-52]] the artifacts were relocated to `~/.local/share/provenance-probe`, outside all eight input repositories. Verified: every input repo clean of probe residue, repo working tree clean, new location outside every input tree. The `/scratch/` gitignore stays as defence-in-depth for the next probe that gets the location wrong.
**Evidence:** semantic_search before/after 2026-08-04; index status files_deleted=594; [[reconnaissance-patterns:R-52]]; relocation verified 2026-08-04
**Gated on:** -

#### PV-60 — Closed: retrieval exposure confirmed, remediated and verified
`finding` · **settled**
