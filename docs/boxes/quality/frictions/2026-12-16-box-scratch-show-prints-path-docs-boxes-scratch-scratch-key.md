---
kind: entry
status: fixing
title: box scratch show prints path docs/boxes/scratch/scratch/<key>.md that does not exist under the repo root; the real file location is not discoverable
created: 2026-12-16
entry_kind: friction
friction_kind: other
log:
- '2026-12-16 inbox created codescout:a1f7dd5b-60d4-43b5-8425-f35dd902929e'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: a1f7dd5b-60d4-43b5-8425-f35dd902929e
severity: low
status_since: 2026-12-17
tool: box
---

Fixed 2026-12-17: branch `fix/friction-wave-3`, commit 8545cee79, merged into experiments at 4cd1127ea. `box scratch show` prints the full path of the file (text and --json); boxes of the repo keep the relative path. Test: `cli::boxes::scratch::tests::show_prints_the_path_of_the_file_it_shows`. Not yet re-measured with scripts/friction-probe.py.
