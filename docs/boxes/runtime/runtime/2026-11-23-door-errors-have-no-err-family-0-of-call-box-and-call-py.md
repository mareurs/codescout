---
kind: entry
status: open
title: 'Door errors have no err_family: 0% of call:box and call:py errors are classified'
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
status_since: 2026-11-23
topics:
- door-rows
---

**Decision for the operator.** Give door errors an `err_family`, so that "the same refusal again" has a key.

**Today.** `friction-probe.py` falls back to `unit + first 60 characters of the message` for a row with no family (`signature()`; `door_message()` strips the exit prefix and the project path first). Measured 2026-11-23: `err_family` is empty on 100% of `call:box` and `call:py` errors; `call:doc` errors have one on 35%. The repeat and recovery tables therefore group every door error under `<unclassified>`, split only by message text.

**What a family adds.** A stable key for a refusal reason (for example "title already in use", "field not declared") that does not change when the wording does, and a count of reasons per verb.

**Cost.** A classifier for door errors in the recorder (Rust) and a decision on the family names. Old rows stay unclassified.
