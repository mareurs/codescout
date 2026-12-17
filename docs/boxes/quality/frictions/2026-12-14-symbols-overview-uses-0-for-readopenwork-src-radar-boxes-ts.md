---
kind: entry
status: fixed-verified
title: 'symbols overview: uses=0 for readOpenWork (src/radar/boxes.ts) although src/radar/radar.ts:7 imports it and :304 calls it; a grep was needed to trust the count'
closed: 2026-12-15
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:84c51ca4-49ab-4cdf-80eb-a741914a799f'
- '2026-12-15 inbox -> fixed-verified codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
session: 84c51ca4-49ab-4cdf-80eb-a741914a799f
severity: low
status_since: 2026-12-15
tool: symbols
---

No detail given.

## Closed

Reproduced on the external consumer repo (workspace pin): the first overview of src/radar/boxes.ts said uses=0 for readOpenWork and hasBoxes and uses=1 for parseBoxJson; the same call once the server was warm said 6, 7 and 12. Cause: while the TypeScript server starts, references answers the file's own declaration and its own calls only. Two fixes, both merged: 122282c22 (another session) makes a startup count of 0 into uses=?; 9080603d0 (fix 17f41493e) adds one note when a nonzero count names places in the definition file alone inside the cold-start window. Tests: a_count_from_this_file_alone_is_provisional_while_the_server_starts, a_count_from_this_file_alone_is_final_once_the_server_is_warm, a_use_in_another_file_makes_the_cold_count_final.
