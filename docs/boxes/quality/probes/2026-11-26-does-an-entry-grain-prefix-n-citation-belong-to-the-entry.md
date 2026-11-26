---
kind: entry
status: live
title: Does an entry-grain PREFIX-N citation belong to the entry whose heading precedes it?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- ledger-health
---

**Measures:** Entry-grain citation attribution — whether a `PREFIX-N` citation belongs to the entry whose heading precedes it. Compares the naive nearest-preceding-heading rule against a section-bounded one and reports the disagreement rate

**Run:** `codescout py <attached script> --calibrate --fence-audit [--ground-truth N] [--json]`

**Know before you run it:** The headline precision is **agreement between two algorithms**, with the bounded rule assumed correct — *not* a labelled set. `--ground-truth N` prints disagreement rows to check by hand. Scope is ledgers declaring `entry_prefix` under `docs/trackers/` excluding `archive/`, so it says nothing about specs, plans, bug files or ADRs, which also carry `PREFIX-N` tokens. Fence detection is a naive ``` toggle — an unbalanced fence silently inverts every line after it, so run `--fence-audit`. Baseline 2026-08-20: **87.9%**, errors 89% concentrated in four ledgers
