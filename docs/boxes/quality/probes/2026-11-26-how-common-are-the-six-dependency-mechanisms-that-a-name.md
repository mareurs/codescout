---
kind: entry
status: live
title: How common are the six dependency mechanisms that a name-based search cannot follow?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- eval-design
---

**Measures:** Prevalence of six dependency mechanisms a name-based search cannot follow: assembled `getattr` names, monkey-patching, string-keyed decorator registries, entry points, callbacks (inverted direction), inheritance

**Run:** `codescout py <attached probe_dependency_vectors.py> ROOT [ROOT …]`

**Know before you run it:** `monkeypatch` requires the assignment target's root to be an **imported** name; without that filter it matches every `self.foo = bar` and reads **38.4% instead of 2.6%**. `callback` counts any locally-defined function passed as a bare `Name` argument, so `sorted(x, key=f)` counts — cross-file callback *registration* is lower. `inherit` counts library base classes, not intra-project ones. `entrypoint` sees only the Python-side `entry_points()` call, never the `pyproject.toml` declaration, so 0.2% is a floor. Baseline 2026-08-26 (8,379 files): inherit **48.0%**, callback **21.6%**, assembled **9.4%**, registry **5.2%**, monkeypatch **2.6%**, entrypoint **0.2%**
