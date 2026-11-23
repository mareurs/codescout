---
kind: entry
status: fixed-verified
title: 'box bugs provenance refuses every entry of the box: find_entry needs abs_path on the doc find row, and the rows of a project-scope find carry key and rel_path only'
closed: 2026-11-23
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 inbox -> fixed-verified codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
session: c49182f2-8453-42a6-ac0e-5ec4bc58f43a
severity: low
status_since: 2026-11-23
tool: codescout box bugs provenance
---

## Evidence (auto)

- row 431661 · call:box bugs/provenance · - · 2026-11-23 18:36:24.360 · exit code 2: NOT DONE — no entry of box `bugs` has the key 2026-11-23-a-red-gate-lane-gave-no-failing-test-name-the-wake-says-only; run `codescout box bugs list` for the keys
- row 431651 · call:box bugs/provenance · - · 2026-11-23 18:35:54.632 · exit code 2: NOT DONE — no entry of box `bugs` has the key 2026-11-23-reaffirm-reads-the-pre-image-of-one-file-and-writes-another; run `codescout box bugs list` for the keys
- row 431641 · call:box bugs/provenance · - · 2026-11-23 18:35:20.582 · exit code 2: NOT DONE — no entry of box `bugs` has the key 2026-11-23-reaffirm-reads-the-pre-image-of-one-file-and-writes-another; run `codescout box bugs list` for the keys
- row 431635 · call:box bugs/provenance · - · 2026-11-23 18:35:12.660 · exit code 2: NOT DONE — no entry of box `bugs` has the key 2026-11-23-reaffirm-reads-the-pre-image-of-one-file-and-writes-another; run `codescout box bugs list` for the keys

## Closed

Fixed on experiments by 2c4808898 (patch-id e1ab6a5e964bf4778dc513861242b8505764588f), the lookup of the row by key and rel_path, and f60e3d741 (patch-id 494aefac70fa4bdb0870997ab12dbe2e4e9401f7), a recorded commit that the run does not name is refused whatever the shape of its bullets. Verified 2026-11-23 on the merged tree in the main checkout: `codescout box bugs provenance <entry> <sha>` on an entry that already records the commit finds it and changes no tracker file; before the fix it answered `NOT DONE: no entry of box bugs has the key ...` for every entry. The test fake of tests/test_box_bugs_provenance.py now returns the real row shape. Two findings of the review stay open as bugs: 2026-11-23-box-adr-check-crashes-with-keyerror-abs-path-it-reads-id-and (the same cause in another verb) and 2026-11-23-the-bugs-readme-shows-the-fix-provenance-bullets-as-a (bare pairs that the core parser does not read).
