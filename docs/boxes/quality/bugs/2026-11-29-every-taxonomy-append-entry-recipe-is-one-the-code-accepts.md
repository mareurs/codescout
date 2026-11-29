---
kind: entry
status: fixed
title: 'every_taxonomy_append_entry_recipe_is_one_the_code_accepts fails: two TAXONOMY rows route to trackers that moved'
anchors:
- docs/TAXONOMY.md sha256:d32b19fa778787db5c4d8e8590407fa9daab31ea393ab518cab58a1304f60cbb
closed: 2026-11-29
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-29 open -> fixed codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
status_since: 2026-11-29
---

**Summary:** The lib test `librarian::tools::append_entry::taxonomy_recipes::every_taxonomy_append_entry_recipe_is_one_the_code_accepts` fails on `experiments` (tip 3eb70ed6c and later), in both gate lanes. Not caused by the file-contract branch: it fails on the main checkout without it.

**Symptom:** `2 TAXONOMY append_entry recipe finding(s)`: `docs/TAXONOMY.md:123 (U-N): routes U-N writes to docs/trackers/codescout-usage-frictions.md, which cannot be read (No such file or directory)`, and the same at line 125 for H-N and `docs/trackers/codescout-usage-hookify.md`.

**Reproduction:** `scripts/with-slot.sh cargo test --lib -- taxonomy_recipes` on the main checkout at 3eb70ed6c: 91 passed, 2 failed (this test and the sidecar one, filed separately).

**Root cause:** not investigated. Both files named were moved or archived (the pika box took codescout-usage-frictions and codescout-usage-hookify, per the skill list); the TAXONOMY rows still name the old paths.

**Fix:** update the two rows to the new home, or drop them. The test says whose file it is: attribute it with `python3 bundled/file-provenance.py docs/TAXONOMY.md` before editing.

**Resume:** re-run the test above after the rows change.

## Closed

No longer reproduces. Verified 2026-11-29 on committed code at 1b1d8ef41 in a clean detached worktree of experiments: cargo test --lib append_entry, 146 passed, 0 failed. Probably fixed by eaa72999b (patch-id 327d22b43f31); I did not bisect, so the cause is not confirmed.
