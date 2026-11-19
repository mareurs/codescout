---
kind: entry
status: open
title: A green Wine filter run is evidence only for the tree it ran on
created: 2026-11-18
direction: code-mode
entry_kind: finding
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/issues/archive/2026-11-18-the-windows-lib-test-build-and-clippy-lane-fail-on-unix-only-test-code-in-box-commit-and-three-cfg-dependent-lints.md
status_since: 2026-11-18
---

**Observed 2026-11-18:** at the residuals stage the run of `scripts/build-windows.sh test --lib -- cli::py::` passed 34 of 34, and it was reported as the Windows state. That tree did not yet contain `codescout box`. After `box` landed on `experiments`, the Windows lib test target did not compile (six errors in `src/cli/boxes/commit.rs`), so the earlier result said nothing about the merged tree. A second effect: those compile errors hid three lints, so the clippy lane needed four runs (7 errors, 1, 2, 0).

**Rule we use now:** name the tree a Windows result ran on, and re-run it on the merged tree before integration. A compile error in the test target means expect more rounds.

**Tracker:** `WIN-38` in `docs/trackers/windows-platform-support.md`.
