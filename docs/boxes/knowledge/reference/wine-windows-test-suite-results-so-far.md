---
kind: entry
status: in-force
title: 'Wine Windows test suite: Results so far'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- 52e82dd3ddd5d6a0: `tag_external_path_returns_project_for_a_uri_*` green with the fix, red (`lib:src` for `project`) on
  the pre-fix line.
- 6d3b04bf30e0fcf9: `tests/test_pid_alive.py` with the fix 7 passed, 1 failed (pid 4, a Wine difference). On a mutant
  that skips `_pid_alive_windows`: the dead-pid case failed, the out-of-range pid raised `OverflowError`; the Ctrl+C
  broadcast did not reproduce.
- 5d2b664a26dfaee3 (archived as 659e1b6e59f10840) REPRODUCED (pyright 1.1.413, `C:\pybig`, cold server, `references` on `pkg.build_chain`, twice):
  base `267d8cd01`, 4 runs: first call partial 4 of 4 (1.0-1.8 s, definition file only, with the warning); the
  immediate second call partial in 2 (0.4 s, 0.5 s) and complete in 2 (after 12.7 s and 11.2 s). HEAD `5cf72a154`,
  3 runs: first call complete 3 of 3 (8.0, 8.3, 8.3 s), second complete (4.3, 6.7, 4.6 s). Recorded in the bug file.

Still needs a real Windows host or CI: the Ctrl+C broadcast, pid 4, backslash file names, and the reporter's project.

**Part of:** [[wine-windows-test-suite-set-up-2026-11-08]]
