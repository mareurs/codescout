---
kind: entry
status: done
title: 'Box call cost: the guide-ledger GC may now cost more than the 65 to 85 ms measured on 2026-11-21'
closed: 2026-12-30
created: 2026-12-14
direction: box
entry_kind: measurement
log:
- '2026-12-14 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
source: knowledge/reference box-core-part-1-known-limits-and-costs
status_since: 2026-12-30
---

On 2026-11-21 (debug build) a `codescout box` call with a session id cost about 65 to 85 ms more than one without: the guide-ledger GC in `GuideLedger::load` walks `~/.local/state/codescout/guide_hints`, then holding about 2,470 files. On 2026-12-14 the directory holds 5,489 files, so the cost has probably grown. It was not measured again.

The cost sits inside `latency_ms` of every `call:box` row, so it also distorts any box timing taken from `usage.db`.

**Done when:** the cost is measured again on the same build kind, and either the GC is bounded or the number is recorded as acceptable.

## Closed

The sweep is bounded: GC_INTERVAL in src/tools/guide_ledger.rs lets it run once a day. Measured 2026-12-30 with the release binary and 10,200 files, median of 15: box runtime/runtime list takes 23 ms with a session id and 19 ms without; box --json 426 ms both ways. The figure of 2026-11-21 came from a debug build.
