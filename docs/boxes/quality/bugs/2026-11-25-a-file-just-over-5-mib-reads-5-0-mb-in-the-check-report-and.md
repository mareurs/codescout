---
kind: entry
status: open
title: A file just over 5 MiB reads 5.0 MB in the check report, and the tree walk is written twice
anchors:
- src/cli/boxes/files.rs sha256:fb43910cb84f3b9cdf5261d898b9192a6aee2fed8cf931b6ca56dda5c7e33582
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
`size_text` cuts instead of rounding, so a file just over 5 MiB prints as `5.0 MB`. The tree walk of `entry_files` and the big-file scan walk the same folders twice with the same code. Found by the Task 8 review.

## Fix
Round the size, and let the big-file scan read the `entry_files` result. Also: `**files/k/f.pdf**` (markdown bold) is not seen as a link, a false negative.

## Resume
Pin the size text with a test at 5 MiB + 1 byte.
