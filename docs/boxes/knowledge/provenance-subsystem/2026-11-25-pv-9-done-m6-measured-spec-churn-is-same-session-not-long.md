---
kind: entry
status: settled
title: 'PV-9: DONE — M6 measured: spec churn is same-session, not long-horizon drift'
closed: 2026-11-25
created: 2026-11-25
entry_kind: gap
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-9
**Type:** gap
**Status:** settled
**Priority:** -
**Title:** DONE — M6 measured: spec churn is same-session, not long-horizon drift
**Detail:** 11,608 commits across 8 repos, 2,743 derivation events (a commit touching >=1 spec AND >=1 code file). 58.4% are followed by SOME later spec change, but the lag distribution is dominated by same-session iteration: median 0.67 days, p75 5.14 days. Thresholded: >7d 12.7%, >30d 5.7%, >90d 2.1%. Highly heterogeneous — 7 of 8 repos sit at 0-3.3% for >30d while one is at 31.2% (>90d 19.8%).
**Evidence:** round2_git.json
**Gated on:** -

#### PV-9 — DONE — M6 measured: spec churn is same-session, not long-horizon drift

**Valid:** dated 2026-10-01

*Re-run 2026-10-01 with `~/.local/share/provenance-probe/git_measure.py`, as a copy that writes to a scratch path so `round2_git.json` was left intact, over the same eight repos: 18,961 commits and 5,779 derivation events, up from 11,608 and 2,743. Followed by a later spec change: 61.0% (3,527 of 5,779). At more than 30 days: 3.96%; at more than 90 days: 1.33%; pooled median lag 0.25 d; the outlier repo `eduplanner-ui` at 27.6% (was 31.2%). The conclusion holds and the long-horizon tail is smaller. The 2026-08 figures were also recomputed the same day from the stored `round2_git.json`: the 11,608 commits, 5.7%, 2.1%, 0.67 d and 31.2% reproduce, but the 58.4% headline does not — pooling that file gives 59.5% (1,632 of 2,743), and of the 247 subsets of two or more repos only two land within 0.06 point of 58.4%, neither a natural population. `PV-24`'s detail still quotes the 2026-08 figures including the 58.4% and was not edited here, being a catalog `params` row. Both runs use the same derivation proxy (a commit touching a spec file and a code file), so they bound how often specs are revised, not whether the revisions were warranted.*

M6 is a measurement — spec churn observed to be same-session rather than long-horizon — and
is true of the corpus as measured on that date. Worth noting at the class line rather than
buried: this entry's title was RECOVERED-VERBATIM on 2026-08-31 after an AUTHORED title had
asserted a *different* claim (*"at any horizon that matters"* vs same-session churn), so the
headline has already drifted once from the measurement beneath it. Declared 2026-09-01.
`gap` · **settled** · repo-gated weak NO · heading added 2026-08-28; title RECOVERED-VERBATIM 2026-08-31 from the desktop catalog, replacing an AUTHORED title that asserted a different claim ("at any horizon that matters" vs same-session churn)
