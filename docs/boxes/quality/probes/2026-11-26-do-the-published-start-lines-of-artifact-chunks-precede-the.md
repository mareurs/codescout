---
kind: entry
status: live
title: Do the published start lines of artifact chunks precede the heading that defines their entry token?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- catalog-health
---

**Measures:** Chunk-vs-file **coordinate drift**: for every `artifact_chunk` carrying an entry token, whether its published `start_line` precedes the line of the heading that DEFINES that token. The by-root variant splits the same count by repo root

**Run:** `codescout py <attached probe-chunk-coord-drift.py>` · `codescout py <attached probe-chunk-drift-by-root.py>`

**Know before you run it:** **The counting rule is `published start_line < defining heading line`, and it measures STALENESS of `artifact_chunk` rows, not the offset arithmetic** — which `docs/issues/archive/2026-09-04-doc-update-stamps-the-content-hash-without-rebuilding-chunks.md` establishes is sound. Reads the machine-local catalog, so a fresh clone reports the machine and not the corpus (`docs/conventions/cross-machine-catalog-resume.md`). **Three defensible numerators, none interchangeable — always quote the population**: measured 2026-09-04 03:40, immediately after a `scope="project"` `reembed=true`, the reindexed root was **0 of 2940** while un-reindexed roots were **143 of 632 (22.63%)** and corpus-wide was **143 of 3572 (4.00%)**. That project-scoped run is what makes this a treated/untreated experiment rather than a single number. **The per-file delta SHAPE does not discriminate** — an early note called `CONSTANT` the staleness signature and `MIXED` the arithmetic one; that is wrong, since insertions at several points in one file shift entries below each by different amounts, and every `MIXED` file measured was in the known-pure-staleness group. **Re-run it rather than citing a stored figure: the defect re-accumulates.** Five hours after reaching 0%, the same root read **16 of 2940 (0.54%)** — all of it `docs/trackers/observer-blindness.md` at a constant `-1`, i.e. the tracker cataloguing defects nobody can see, made unobservable by the mechanism it catalogues
