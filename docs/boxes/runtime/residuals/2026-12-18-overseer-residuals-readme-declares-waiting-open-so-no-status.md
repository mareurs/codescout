---
kind: entry
status: open
title: 'overseer/residuals readme declares waiting: open, so no status of that collection takes revisit_by or revisit_when; it should be waiting: blocked'
created: 2026-12-18
entry_kind: residual
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
status_since: 2026-12-18
---

Seen 2026-12-17 while fixing the revisit_by refusal. File: /home/marius/work/claude/overseer/docs/boxes/overseer/residuals/readme.md line 16 (`waiting: open`, checked 2026-12-18, still there). A status of class `open` takes no date (StatusClass::needs_revisit is true only for blocked and deferred), so `block`/`add --revisit_by` and `--revisit_when` are refused for every entry of that collection. Fix: declare `waiting: blocked` in the statuses of that readme, in the overseer repository (outside this repository; not touched here). Not checked: whether an entry already holds `status: waiting`, which the change would then validate against the new class.

**Promoted from:** scratch box of session b813118c-f716-451e-aaf0-9aa35cbac831, entry 2026-12-18-overseer-residuals-readme-declares-waiting-open-so-no-status (moved by the root view of session 53442150-b8fe-42da-8e11-5db8672645c2)
