---
kind: entry
status: fixed
title: provenance keeps the old status without a word when the box readme is not in the catalog
anchors:
- '.codescout/box/scripts/quality/bugs/provenance.py sha256:a8f3dd98dd1fab8ad55bed8ecb025c9e62b6a0314d6d6694623b42cc3fcd013f'
closed: 2026-11-28
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-26 open -> landed codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-11-28 landed -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** `provenance` moves an `open` entry to `landed` only when `declared_statuses()` finds the collection readme in the catalog and the readme declares `landed: open`. When the readme is not in the catalog, `declared_statuses()` returns `{}`, the move is skipped, and the verb prints only the entry key. The agent sees no sign that the status stayed `open`.

**Symptom:** `codescout box quality/bugs provenance <key> <sha>` prints `<key>` and writes `## Fix provenance`, but `status:` stays `open`. The expected output is `<key>; status landed`.

**Reproduction:** a scratch git repo with a committed readme that declares `landed: open` and a `provenance.py` copy, no catalog row for the readme (`codescout call doc '{"action":"find","filter":{"rel_path":{"eq":"docs/boxes/quality/bugs/readme.md"}}}'` returns `count: 0`, `unindexed_files: 1`). In the real codescout checkout the same lookup returns the readme with `landed: open`, so the move works there. HEAD `8835b631c`, 2026-11-26.

**Root cause:** `.codescout/box/scripts/quality/bugs/provenance.py`, `declared_statuses()` and `write_provenance`: `moves = declared.get(status) == "open" and declared.get(LANDED) == "open"`. An empty map and a box that does not declare `landed` give the same silent result.

**Fix:** none yet. Options: read the readme from the file (the box directory is known) instead of the catalog; or print `status unchanged: readme not in the catalog` when the map is empty.

**Tests added:** none.

**Resume:** choose the fix, add a test with a readme missing from the catalog.

## Fix provenance

- **SHA:** `bd4cc5e74a6076958533fe20d7afda0535bd4ebb` (`experiments`)
- **patch-id:** `9de295100d01218f118bcf41433e483348682853`

## Closed

Fixed in bd4cc5e74 (patch-id 9de295100d01): write_provenance names the unchecked case with NOT_CHECKED (provenance.py:40, :277-284), and test_provenance.py pins the exact output.
