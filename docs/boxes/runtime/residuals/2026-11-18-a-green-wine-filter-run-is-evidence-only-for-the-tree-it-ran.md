---
kind: entry
status: done
title: A green Wine filter run is evidence only for the tree it ran on
closed: 2026-11-21
created: 2026-11-18
direction: code-mode
entry_kind: finding
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/issues/archive/2026-11-18-the-windows-lib-test-build-and-clippy-lane-fail-on-unix-only-test-code-in-box-commit-and-three-cfg-dependent-lints.md
status_since: 2026-11-21
---

**Observed 2026-11-18:** at the residuals stage the run of `scripts/build-windows.sh test --lib -- cli::py::` passed 34 of 34, and it was reported as the Windows state. That tree did not yet contain `codescout box`. After `box` landed on `experiments`, the Windows lib test target did not compile (six errors in `src/cli/boxes/commit.rs`), so the earlier result said nothing about the merged tree. A second effect: those compile errors hid three lints, so the clippy lane needed four runs (7 errors, 1, 2, 0).

**Rule we use now:** name the tree a Windows result ran on, and re-run it on the merged tree before integration. A compile error in the test target means expect more rounds.

**Tracker:** `WIN-38`, an entry of the box `windows` (`docs/trackers/ledgers/windows/2026-11-25-win-38-unix-only-test-code-in-the-box-commit-module-broke.md`).

**Closed 2026-11-21:** the lesson is recorded in `WIN-38` (paragraph Lesson, read on 2026-11-21). The rule above stands as written and has no check of its own. A live run on a Windows host is still open in [[2026-11-18-no-live-run-of-codescout-py-call-doc-and-box-on-windows]].
