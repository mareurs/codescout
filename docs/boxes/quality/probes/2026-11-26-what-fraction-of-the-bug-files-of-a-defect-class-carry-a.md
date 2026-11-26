---
kind: entry
status: live
title: What fraction of the bug files of a defect class carry a declared caveat?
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

**Measures:** **Declared-uncertainty density per defect class** — what fraction of a `cluster/`'s bug files carry an `unverified:` field. Answers the axis promotion does not read: `issue-clusters.md` gates on `n>=3` across `>=2` subsystems, and **neither bar reads confidence**. Sibling of the census, which measures the same corpus along count

**Run:** `python3 scripts/probe-caveat-density.py [--since YYYY-MM] [--exclude-harness-gap] [--min-n N] [--by-month] [--json]`. The script stays where it is: it loads `scripts/pre-commit-ledger-counts.py` from the same folder, and that hook cites it.

**Know before you run it:** **Read the top, never the bottom.** It counts *declared* uncertainty on a voluntary field, so a high rate IS evidence of doubt and a low rate is NOT evidence of confidence — absence means "nothing outstanding" and "nobody wrote one" identically, and no larger corpus separates them. **Two confounds, both measured, both controlled by default:** the field barely existed before 2026-07 (0% → 26% → 33%, so an unwindowed comparison measures convention adoption — see `--by-month`), and files citing `scripts/` run 43% against 25% because `scripts/` has no test harness, which is a subsystem property not an epistemic one. A third alternative was tested and REJECTED: open-vs-terminal is flat at 30%/29%. `_self_check` reds if membership diverges from the ledger gate, verified by observed RED at both guarded sites — but it shares `cluster_tags`/`frontmatter` with that gate, so a defect *inside* those is invisible to it

**Row source:** [`scripts/probe-caveat-density.py`](../../../../scripts/probe-caveat-density.py)
