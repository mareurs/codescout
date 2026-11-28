---
kind: entry
status: fixed
title: A document the derived index cannot read is refused with its absolute path in the message
anchors:
- src/librarian/tools/get_derived.rs sha256:ca3c6c8acb2fd4690f255e0f6e8ef9a1d2289facb0a4ac3e78edfc1ac0e6cc55
closed: 2026-11-28
created: 2026-11-27
entry_kind: bug
log:
- '2026-11-27 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** A write whose document the derived index cannot read (a mode-000 file in the checkout) is refused with a message that names the file by its absolute path. `get_derived::refuse_unless_recoverable` says it keeps "its outermost message only (an inner git message can name an absolute path)", and the outermost message here already holds the path. Every guarded writer resolves through this refusal. Found while tightening `doc_move_refuses_up_front_a_file_it_cannot_read` in E7c-2 Task 4.

**Symptom (verbatim, from a run of that test on `feat/e7b2-params-refusal-20261125`):** `the derived index of this checkout could not be read: reading a/x.md in the working tree: /dev/shm/.tmpIqDEpU/repo/a/x.md: Permission denied (os error 13)`

**Reproduction:** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib doc_move_refuses_up_front_a_file_it_cannot_read -- --nocapture`, with a `eprintln!("{}", msg(&e))` after the `expect_err` in `src/librarian/tools/link_dir_tests.rs`. Runs as a non-root user only (the test skips as root). `git rev-parse HEAD` of the run: a child of `16f6ce206`.

**Root cause:** the io error of the working-tree read carries the path in its Display, and the index builder wraps it as `reading <rel> in the working tree: <io error>`. `src/librarian/tools/get_derived.rs:322-327` formats `{e}` of that.

**Fix:** drop the io error's path (name the kind, `Permission denied`) in the index read error, or name only the repo-relative path, then add an `assert_names_no_path` leg to the mode-000 test.

**Tests added:** none. The test above pins the prefix and `Permission denied`, not the absence of a path.

**Resume:** find where the index builder builds `reading <rel> in the working tree`.

## Closed

Fixed in 06e70ab0d (patch-id db42f64b9c41) on experiments, reviewed by an Opus reviewer and green in the gate: Verified the defect: the mode-000 refusal read "reading a/x.md in the working tree: /dev/shm/.tmp.../repo/a/x.md: Permission denied (os error 13)". In read_present_with (src/librarian/derived/worktree.rs) the Io arm now strips the door's leading "<abs path>: " prefix, so the message keeps the repo-r
