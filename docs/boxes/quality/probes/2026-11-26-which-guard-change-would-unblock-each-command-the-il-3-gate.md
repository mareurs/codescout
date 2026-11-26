---
kind: entry
status: live
title: Which guard change would unblock each command the IL-3 gate refused?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- hooks
---

**Measures:** The IL-3 refusal population across every `.codescout/usage.db`, bucketed by which guard change (if any) would unblock each command — the instrument for deciding whether a proposed loosening has a non-empty trigger set

**Run:** `codescout py <attached probe_il3_refusals.py> [--self-test] [--show BUCKET]`

**Know before you run it:** **A re-implementation of the guard, not the guard** — its verdicts are worth exactly what `--self-test` is worth, so run that first; it exercises one case per reportable bucket. The corpus spans guard versions, so `stale-already-allowed` is refusals a later fix already retired — it is not a defect count. Attribution asks whether a fix *alone* flips a command; one needing two lands in `needs-two-or-more-fixes`, in neither contributor's bucket. Retention-swept, so every count is a floor. **The first version of this script did not split on `;`/`&&` and so reproduced the exact defect it was measuring**, reading `find … \| wc -l && cat …` as one pipeline and mis-crediting a bucket by 34 rows. Baseline 2026-08-27: 37 dbs, 703 refusals — 82.6% correctly blocked, 14.7% already retired, 2.7% (19) fixed by `18f8f9d1`
