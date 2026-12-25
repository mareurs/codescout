---
kind: entry
status: done
title: 'Miss: the idle clock that D3 and D10 read is last git touch, and bulk commits keep resetting it'
closed: 2026-12-25
created: 2026-10-30
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-29 — Miss: the idle clock that D3 and D10 read is last git touch, and bulk commits keep resetting it

**Valid:** dated 2026-10-30

**Observed:** the 2026-10-30 sweep. D10 listed 17 session logs idle for 21 days or more. Ten of them show the touch date 2026-10-01, from two commits (`744ec80df`, `7cd664dd9`) that rewrote their `append_entry` recipes. The newest dated entry in those ten logs is 2026-08-17 to 2026-09-28, so their real idle time is 33 to 74 days. D3's 23 files tell the same story: their last touches are `1ec456a48` (an augmentation export), `937161bdc` (retire dead tool names), `683a14b4c` (repoint id-shaped tokens) and similar bulk commits. None of those is work on the tracker.

**Verdict:** a `miss`. The detectors cannot tell a bulk touch from a real one, so the clock reads younger than the work, and any threshold fires late. The reverse also happens: a sweep that commits to a log resets its clock.

**Proposal:** replace "last git touch" with the date of the newest dated entry (`**Valid:** dated`, the entry's `**Observed:**` date, or the Index row date). Fall back to last touch only when no entry carries a date. Cost: one parse per ledger, and logs without dated entries keep the old clock.

**Cost of not fixing it:** a sweep spends its first hour re-deriving real activity, as this one did.

**A finding is not automatically a fix.** A log with a recent real entry and a bulk touch is still live. The newest-entry date answers that question.

## Closed

still true; it lives on as the friction claude-plugins:2026-12-25-tracker-hygiene-the-idle-clock-is-the-last-commit-and-bulk
