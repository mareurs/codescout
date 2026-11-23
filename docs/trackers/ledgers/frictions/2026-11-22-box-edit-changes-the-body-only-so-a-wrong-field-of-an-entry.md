---
kind: entry
status: inbox
title: box edit changes the body only, so a wrong field of an entry cannot be corrected
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
session: 8ad21061-c9f3-4a3a-8d6a-8f7d4017da16
severity: low
status_since: 2026-11-22
tool: box
---

Same request as [[2026-11-23-no-verb-of-the-adr-box-changes-a-field-of-an-entry-edit]], which carries the full text.

## Evidence (auto)

- row 418101 · call:box debug/edit · - · 2026-11-22 23:20:06.059 · exit code 2: `needs` is not a key of `edit`; the keys are: old, new
- row 418100 · call:box debug/edit · - · 2026-11-22 23:20:06.020 · exit code 2: `verified_at` is not a key of `edit`; the keys are: old, new
- row 418099 · call:box debug/edit · - · 2026-11-22 23:20:05.984 · exit code 2: `blind_spot` is not a key of `edit`; the keys are: old, new
- row 418095 · call:box debug/edit · - · 2026-11-22 23:19:58.682 · exit code 2: in entry `<project>/docs/trackers/ledgers/debug/2026-11-22-time-a-cargo-build-in-four-steps-cold-no-op-one-line-lib.md` of box `debug` (line 1 of its body is line
- row 418089 · call:box debug/edit · - · 2026-11-22 23:19:49.325 · exit code 2: in entry `<project>/docs/trackers/ledgers/debug/2026-11-22-time-a-cargo-build-in-four-steps-cold-no-op-one-line-lib.md` of box `debug` (line 1 of its body is line
