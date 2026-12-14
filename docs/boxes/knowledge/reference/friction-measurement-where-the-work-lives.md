---
kind: entry
status: dropped
title: 'Friction Measurement: Where the work lives'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- **Design**: `capability-proposals:CAP-9` — five items, ordered, with a substrate check and
  four open questions. Items 1-2 (attribution fix, `S-A OR S-B`) are prerequisites; 3-5 each
  have an open decision. **Start at the attribution bug, not the detector.**
- **Bugs**: six filed 2026-08-20 in `66654f53` (patch-id
  `8ddbe5e10a9851ec7b7db241e4590b51956a09df`) under `docs/issues/2026-08-20-*`. **As of 2026-10-19
  all six are `status: fixed` and archived** (`docs/issues/archive/2026-08-20-*`) — the `cc.py` cost double-count, fixed cross-repo in
  `llm-proxy:38d80eb`; the `err_family` NULL head, fixed in `4c7608ee`
  (patch-id `ec94d2846dc69de4f1db40928ba995d53ddcbb42`), 69 of 73 now classify with 4
  one-off residue by design; and the `friction_target` alias gap, fixed in `db76f69a`
  (patch-id `bac32905dd0eb7ebb2fc156cb651723cbd2be00a`). That fix added `file_path` and
  `rel_path` only: `command`-addressed calls (438 rows) remain target-less **by decision**,
  and historical rows were **not** backfilled, so any attribution figure computed over rows
  written before `db76f69a` still understates coverage.
- **Tool-usage lessons**: box `codescout/tool-usage-patterns`, entries `t-25` (corrected, with the decay story) and
  `t-26` (grep-vs-structured-telemetry, with false-positive rates), in `docs/boxes/codescout/tool-usage-patterns/`.
- **Prior art that must be read first**: `2026-08-15-tool-usage-investigation:TU-7` and
  `2026-08-16-iron-law-gate-firing-audit`. Both are dated snapshots whose own contracts forbid
  extending them — new evidence opens a new dated document.
- **`pika_observations`** exists in `usage.db` with a full typed schema, created by a buddy plugin
  skill (codescout does not own the DDL). The 30-day retention sweep (`write_record` in
  `src/usage/db.rs`) now spares any `tool_calls` row a `pika_observations` row still points at
  (when the table exists), because `usage.db` never enables `PRAGMA foreign_keys` and its
  `ON DELETE CASCADE` therefore never fires — `docs/issues/archive/2026-08-20-pika-observations-orphaned-by-the-retention-sweep.md`,
  `status: fixed`, pinned by `retention_spares_a_row_referenced_by_a_pika_observation`.

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]

## Closed

Archived 2026-12-14 at the operator's word. A list of pointers whose own text says all six bugs of 2026-08-20 are fixed and archived (re-checked 2026-10-19); the design item CAP-9 and the TU-7 prior art are cited from the entries that remain and from tool-usage-patterns.
