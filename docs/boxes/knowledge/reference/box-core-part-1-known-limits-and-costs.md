---
kind: entry
status: in-force
title: 'Box core part 1: Known limits and costs'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- About 65 to 85 ms per `codescout box` call with a session id: the guide-ledger GC runs in `GuideLedger::load` over about 2,470 files in `~/.local/state/codescout/guide_hints`. It sits inside `latency_ms` of every `call:box` row. Measured 2026-11-21, debug build: 88 ms without an id, 151 to 174 ms with one.
- `box frictions` opens at 14,413 bytes on a first call (card) and 13,694 bytes after, against 12,922 bytes before; over the inline budget until part 2 shortens the readmes. The core line, the schema and the own verbs are inside the first 1,900 bytes.
- The card shows once per session id. A subagent, a session after compaction, and a script verb under `--json` on a first call get only the `core:` line or nothing. An unwritable hints directory prints the card on every call.
- `help` is a reserved key; nothing stops a collection named `help`, and it could not be opened.
- A `check.py` that exits 1 records as a success row, like a `check` with findings.
- `run_verb_with` (`pub`, `src/cli/boxes/run_verb.rs`) finds scripts through `names::script`. Fixed in `9ace0ecbb` (2026-11-21): `names::script` returns `None` for `find`, `help`, `list` and `show`, so a caller cannot run `list.py`; `check.py` is found.

**Checked 2026-12-14:** `~/.local/state/codescout/guide_hints` now holds 5,489 files (2,470 when measured), so the guide-ledger GC cost of the first limit has probably grown. It was not measured again.

**Part of:** [[box-core-part-1-what-was-deferred-what-costs-what-2026-11-21]]
