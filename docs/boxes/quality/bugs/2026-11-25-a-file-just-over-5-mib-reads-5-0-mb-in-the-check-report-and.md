---
kind: entry
status: fixed
title: A file just over 5 MiB reads 5.0 MB in the check report, and the tree walk is written twice
anchors:
- src/cli/boxes/files.rs sha256:fb43910cb84f3b9cdf5261d898b9192a6aee2fed8cf931b6ca56dda5c7e33582
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`size_text` cuts instead of rounding, so a file just over 5 MiB prints as `5.0 MB`. The tree walk of `entry_files` and the big-file scan walk the same folders twice with the same code. Found by the Task 8 review.

## Fix
Round the size, and let the big-file scan read the `entry_files` result. Also: `**files/k/f.pdf**` (markdown bold) is not seen as a link, a false negative.

## Resume
Pin the size text with a test at 5 MiB + 1 byte.

## Fix provenance

- **SHA:** `b352a844ae5a45c5497760766876d84af2092ac6` (`experiments`)
- **patch-id:** `cd79fc0f77fae2b70c0e08c9c3cab8419185f011`

## Closed

Fixed in b352a844a: size_text rounds to the nearest tenth (a size that rounds to 1024 of a unit reads in the next unit); the big-file scan reuses one walk_files with entry_files (a link is still never a big committed file); a link in markdown bold is read. Note: the headline case is not changed by rounding: 5 MiB + 1 byte is 5.0000002 MB and still reads 5.0 MB at one decimal (pinned in a test); only sizes like 1535 B (1.5 KB, was 1.4) and 1048575 B (1.0 MB, was 1023.9 KB) changed.
