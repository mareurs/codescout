---
kind: entry
status: in-force
title: 'Friction Measurement: READ THIS FIRST — frequency is not friction, and the project has said so three times'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

**Before ranking `err_family` by count and reporting the top family as a friction problem,
read `2026-08-15-tool-usage-investigation:TU-7`.** It exists to stop exactly that:

> *"Ranking error families by count puts `il3_pipe_to_trimmer` (262) near the top. It is
> **healthy**... So frequency is not the signal — recovery is."* — TU-7, 2026-08-15, whose
> augmentation prompt adds that it was *"recorded specifically so it is not re-litigated by
> someone ranking error families by count."*

Sequence, because it is the cautionary tale: TU-7 records it (2026-08-15) → the Iron-Law
Gate Firing Audit replicates it, 96%/3%, and repeats the warning (2026-08-16) →
`tool-usage-patterns:T-25` ranks by count anyway and calls IL-3 "the single largest friction
family in the corpus" (2026-08-19) → a five-agent pass re-derives TU-7 from scratch at ~150k
tokens (2026-08-20). **A well-written negative result with an explicit do-not-re-litigate
note did not survive four days.** The decay was a stale *warning*, not a stale fact, which no
freshness check flags. Live datapoint for `capability-proposals:CAP-7`.

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]
