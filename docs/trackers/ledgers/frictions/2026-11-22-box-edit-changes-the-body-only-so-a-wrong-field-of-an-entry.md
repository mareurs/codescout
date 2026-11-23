---
kind: entry
status: duplicate
title: box edit changes the body only, so a wrong field of an entry cannot be corrected
closed: 2026-11-23
created: 2026-11-22
entry_kind: friction
friction_kind: other
log:
- '2026-11-22 inbox created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-11-23 inbox -> duplicate codescout:85b4e250-2773-4d70-a678-6ed309250f04'
session: 8ad21061-c9f3-4a3a-8d6a-8f7d4017da16
severity: low
status_since: 2026-11-23
tool: box
---

Same request as [[2026-11-23-no-verb-of-the-adr-box-changes-a-field-of-an-entry-edit]], which carries the full text.

## Evidence (auto)

- row 418101 · call:box debug/edit · - · 2026-11-22 23:20:06.059 · exit code 2: `needs` is not a key of `edit`; the keys are: old, new
- row 418100 · call:box debug/edit · - · 2026-11-22 23:20:06.020 · exit code 2: `verified_at` is not a key of `edit`; the keys are: old, new
- row 418099 · call:box debug/edit · - · 2026-11-22 23:20:05.984 · exit code 2: `blind_spot` is not a key of `edit`; the keys are: old, new
- row 418095 · call:box debug/edit · - · 2026-11-22 23:19:58.682 · exit code 2: in entry `<project>/docs/trackers/ledgers/debug/2026-11-22-time-a-cargo-build-in-four-steps-cold-no-op-one-line-lib.md` of box `debug` (line 1 of its body is line
- row 418089 · call:box debug/edit · - · 2026-11-22 23:19:49.325 · exit code 2: in entry `<project>/docs/trackers/ledgers/debug/2026-11-22-time-a-cargo-build-in-four-steps-cold-no-op-one-line-lib.md` of box `debug` (line 1 of its body is line

## Closed

Duplicate of [[2026-11-23-no-verb-of-the-adr-box-changes-a-field-of-an-entry-edit]], which carries the full text. The fix is `edit` with {"title": …, "fields": {…}} (5f9f63a9e, patch-id 0b20c5c4181c50f1b0549ffc72d3086bb81f8b7e); the entry stays open until the verb is checked in a rebuilt binary.
