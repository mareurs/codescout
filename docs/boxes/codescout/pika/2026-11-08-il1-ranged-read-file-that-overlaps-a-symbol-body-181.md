---
kind: entry
status: open
title: 'IL1 ranged `read_file` that overlaps a symbol body: 181 refusals in 14 days, and the raw IL1 predicate is a 98% false positive'
created: 2026-11-08
entry_kind: friction
status_since: 2026-11-25
---

### U-55 — IL1 ranged `read_file` that overlaps a symbol body: 181 refusals in 14 days, and the raw IL1 predicate is a 98% false positive

**Valid:** dated 2026-11-08

**When:** Pika audit, window 2026-10-25..2026-11-08, `err_family='il1_read_overlaps_symbol'`.

**Pattern (Iron Law 1):** a line-ranged `read_file` over a range that covers a symbol body, where `symbols(name, include_body=true)` is the intended call.

**Tool called:** `read_file`, e.g. `{"path":"src/server.rs","start_line":630,"end_line":790}` and `{"path":"src/tools/semantic/semantic_search.rs","start_line":770,"end_line":850}`.

**Should have called:** `symbols(name=..., include_body=true)`.

**Whistle delivered:** yes, a refusal naming the overlap.

**Recurrence:** 181 in the window (106 in the last 7 days per `pika_observations` id 9), 316 lifetime.

**Measurement note, not violations:** the raw IL1 predicate "source file read" is a 98% false positive. 1845 of 1875 source reads in the window are ranged and allowed. Only the 181 overlap refusals are slips. Any Pika scan must count `err_family`, never source reads.

**Severity:** medium.

**Status:** open. No new hook: the gate exists; the open question is whether the refusal teaches the predicate (see [[2026-11-25-a-24-iron-law-refusals-teach-the-call-not-the-predicate-96:A-24]], [[codescout-pika:U-48]]).
