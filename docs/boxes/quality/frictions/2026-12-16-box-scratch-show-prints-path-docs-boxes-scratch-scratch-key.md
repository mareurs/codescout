---
kind: entry
status: fixed-verified
title: box scratch show prints path docs/boxes/scratch/scratch/<key>.md that does not exist under the repo root; the real file location is not discoverable
closed: 2026-12-18
created: 2026-12-16
entry_kind: friction
friction_kind: other
log:
- '2026-12-16 inbox created codescout:a1f7dd5b-60d4-43b5-8425-f35dd902929e'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: a1f7dd5b-60d4-43b5-8425-f35dd902929e
severity: low
status_since: 2026-12-18
tool: box
---

Fixed 2026-12-17: branch `fix/friction-wave-3`, commit 8545cee79, merged into experiments at 4cd1127ea. `box scratch show` prints the full path of the file (text and --json); boxes of the repo keep the relative path. Test: `cli::boxes::scratch::tests::show_prints_the_path_of_the_file_it_shows`. Not yet re-measured with scripts/friction-probe.py.

## Closed

Remeasured 2026-12-18: scratch show ran on builds that hold 8545cee79 (rows 637262, 643293 to 643296); box rows store no output, so the check is a replay: scratch --session <id> show <key> --full prints path: <absolute path under the resident box store>, and the file exists there. Evidence is a replay, not a scripts/friction-probe.py run.
