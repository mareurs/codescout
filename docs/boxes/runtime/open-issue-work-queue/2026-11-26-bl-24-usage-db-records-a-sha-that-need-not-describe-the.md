---
kind: entry
status: done-archived
title: 'BL-24: usage.db records a sha that need not describe the built code'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-24
**Task:** usage.db records a sha that need not describe the built code, and drops the dirty bit build.rs already computes
**Status:** done-archived
**Phase:** 2
**Bug:** [[2026-08-16-usage-db-records-a-sha-that-need-not-describe-the-built-code]]
**Next:** Done, archived. tool_calls gains codescout_dirty (additive+nullable; NULL = predates the column, honestly different from 0). Rather than a 17th positional param on a fn already carrying too_many_arguments — which re-creates the very affordance that lost the flag — the sha and bit became ONE value: BuildProvenance{sha,dirty} with ::current(), taken by Into so ~16 fixtures compile untouched. The self-describing '536b9581-dirty' option was REJECTED: it fragments GROUP BY codescout_sha, which is the column's whole purpose; fixed the ADVICE instead (dated addendum on the archived jsonpath bug). the_recorder_never_assumes_a_clean_build scans usage/mod.rs source, because no runtime assertion distinguishes 'recorded clean' from 'assumed clean' — and it caught my own explanatory comment quoting the env var on first run. Gate: 3982 tests.

### BL-24 — usage.db records a sha that need not describe the built code
**done**
