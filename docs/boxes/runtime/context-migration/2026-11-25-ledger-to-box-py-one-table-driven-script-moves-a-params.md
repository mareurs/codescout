---
kind: entry
status: done
title: 'ledger-to-box.py: one table-driven script moves a params ledger into a box (E7b-3)'
closed: 2026-12-17
created: 2026-11-25
entry_kind: script
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Where:** `docs/research/data/2026-11-26-e7b3-ledger-to-box.py` (plan `docs/superpowers/plans/2026-11-26-artifact-identity-plan-e7b3-params-ledgers-into-boxes.md`). Run from the repository root: `python3 -I <script> <ledger>|all <mode>`.

**What it does:** a params ledger keeps its typed rows only in the old catalog and its text in the old file, so no tool sees both. The script reads the catalog read-only (`?mode=ro`) and the old file from `HEAD`, joins them by old id, and files one box entry per id. The entry is the row (every field a `**Field:** value` line) followed by the section of the old file, verbatim.

**Modes:** `table` (one line per id: row and section present, proposed status), `proposal` (writes the status mapping file), `apply` (`codescout box <key> add` per entry not yet present; refuses until the mapping holds a status that the box readme declares for every id), `verify` (every entry against its row and section, `N of N`), `cut` (prints the old file without the entry sections: what the history note keeps).

**How to reuse it for another ledger:** add one row to `LEDGERS` (artifact id, old file, box home, entry kind, the params field that proposes the status). Nothing else is ledger-specific: the section is found by the id in its heading, to the next heading of the same or a higher level. A row with no section is filed from its fields alone; `table` names it `ROW-ONLY`.

**Why this and not `trackers apply`:** `trackers apply` moves the text and drops the typed fields and the status of the params row (see the lesson on `claim-decay`). `verify` is the evidence that nothing was lost.

**Limit:** a 16-hex id in an entry that nothing resolves is refused by the commit guard `dead-artifact-ids`; list it in the ledger's `dead` map and the script fences it.

## Closed

Swept 2026-12-17. The script exists (docs/research/data/2026-11-26-e7b3-ledger-to-box.py), its target boxes exist, and the source ledgers are gone from docs/trackers.
