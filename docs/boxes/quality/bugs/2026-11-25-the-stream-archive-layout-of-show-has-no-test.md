---
kind: entry
status: fixed
title: The stream-archive layout of show has no test
anchors:
- src/cli/boxes/read.rs sha256:90575739818833844e98d30c2df63495aa4831b6e2a164a9aee22870b8521393
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`show` strips an `/archive` suffix from the entry folder (`read.rs`, `entry_dir.strip_suffix("/archive")`) to find the files of an archived stream entry. No test covers `streams/archive/<stream>/<key>.md`.

## Fix
Add a test that shows an archived stream entry with files, and check that the paths are repository-relative.

## Resume
Write the test first. It may expose a wrong folder.

## Fix provenance

- **SHA:** `3d73d214f72d61e421ed27c82fb5cdeb73c13d19` (`experiments`)
- **patch-id:** `b46f8902ac5b8a5724843be2d9c482243486910a`

## Closed

Test added in 3d73d214f (show_of_an_archived_stream_entry_lists_its_files_by_repository_path; red when the folder is wrong). It showed the `/archive` strip was dead code: under the flat layout an archived entry stays in its collection folder, so the strip is removed and the comment corrected.
