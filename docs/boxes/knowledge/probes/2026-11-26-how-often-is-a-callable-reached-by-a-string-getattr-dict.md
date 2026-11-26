---
kind: entry
status: retired
title: How often is a callable reached by a string (getattr, dict lookup, config key)?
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
<!-- audit-doc-refs:ignore-refs `scripts/probe_string_dispatch.py` — a script that is no longer in the tree -->

**Measures:** How often a callable is reached by a **string** — `getattr(x,"n")`, `D["n"]()`, `globals()["n"]`, or a config key — the LEXICAL_ONLY mechanism. Unit is the **file**

**Run (retired):** `scripts/probe_string_dispatch.py ROOT [ROOT …]`

**Know before you run it:** Restricted to **DISTINCTIVE** names (len ≥ 8, snake_case, defined exactly once) because bare-name reference matching is invalid otherwise: the unrestricted first version collected **495,054 "references" across 1,209 names** (~409 each — `get` matching every `.get(`) and reported 0.62%, wrong by 14×. The restriction excludes short and common names, where string dispatch may well be commoner. Config scan is word-boundary regex; requiring quotes silently dropped YAML/TOML bare keys and undercounted 5× (13 → 66 names). Baseline 2026-08-26: **8.5%** of dependent files reach a callable *only* by string, while **18.5%** of all files contain string dispatch somewhere — those answer different questions, do not swap them

**Retired 2026-11-27:** a one-off prevalence measurement; the script was last touched on 2026-08-26 and has no test. Outside archived and research documents, nothing but the horizon entry of this move cites it. The figures above are the result worth keeping.

**Script:** `scripts/probe_string_dispatch.py`, removed from the tree in the commit that files this entry. Recover it with `git log --all -- scripts/probe_string_dispatch.py`.
