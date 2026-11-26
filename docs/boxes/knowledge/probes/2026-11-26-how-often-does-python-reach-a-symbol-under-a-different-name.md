---
kind: entry
status: retired
title: How often does Python reach a symbol under a different name (from X import Y as Z)?
tags:
- probe
closed: 2026-11-26
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 retired created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- eval-design
---
<!-- audit-doc-refs:ignore-refs `__init__.py` `scripts/probe_import_rename_density.py` — a file name quoted as a population member, and a script that is no longer in the tree -->

**Measures:** How often real Python reaches a symbol under a **different name** (`from X import Y as Z`, `Z != Y`) — the CHASE_REQUIRED mechanism of the blast-radius eval. AST-based, reports the population rate *and* the rate conditional on symbols renamed at least once

**Run (retired):** `scripts/probe_import_rename_density.py ROOT [ROOT …]`; `--help` lists the baseline corpora

**Know before you run it:** **The headline is the CONDITIONAL rate and the two differ by 11×** — 3.31% of all binding sites, 38.1% restricted to symbols renamed somewhere. Quoting the population rate answers a different question. "Renamed at least once" is corpus-size-dependent, so a larger corpus qualifies more symbols by construction. Counts binding **sites**, not files. Star-imports (691 at baseline) hide symbol identity entirely. Baseline 2026-08-26: 8,517 files / 72,968 sites, conditional **38.1%**, `__init__.py` re-export surface 42.6%. Kotlin comparison, by grep: **16 aliased of 16,703 imports (0.10%)**

**Retired 2026-11-27:** a one-off prevalence measurement; the script was last touched on 2026-08-26 and has no test. Outside archived and research documents, nothing but the horizon entry of this move cites it. The figures above are the result worth keeping.

**Script:** `scripts/probe_import_rename_density.py`, removed from the tree in the commit that files this entry. Recover it with `git log --all -- scripts/probe_import_rename_density.py`.
