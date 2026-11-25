---
kind: entry
status: fixed
title: 'WIN-38: Unix-only test code in the box commit module broke the Windows test build; compile errors hid three lints'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-38
**Area:** test-portability
**Since:** 2026-11-18
**Ref:** docs/issues/archive/2026-11-18-the-windows-lib-test-build-and-clippy-lane-fail-on-unix-only-test-code-in-box-commit-and-three-cfg-dependent-lints.md
**Old status:** fixed
**Summary:** The windows-gnu lib test build and clippy lane were red on unix-only test code in the box commit module (six compile errors) and on three cfg-dependent lints that the compile errors hid; fixed in 60cd2553d, clippy exits 0 and the Wine run of cli::py:: passes 34 of 34. A compile error in the test target hides the lints behind it, so expect rounds. No live Windows run was made.

**Valid:** dated 2026-11-18

**Observed 2026-11-18 at `72cbeae68`.** `scripts/build-windows.sh clippy --all-targets -- -D warnings` exited 101 with 7 errors in the lib test target: six compile errors in `src/cli/boxes/commit.rs` (`std::os::unix::fs::symlink`, `Permissions::from_mode`, the `PermissionsExt` import, none gated) and `unused-mut` in `src/librarian/tools/event_create.rs`. After those were fixed, two more appeared that the compile errors had hidden: `dead_code` for the `retrying_on_error` test helper in `src/lsp/client.rs` (its callers use `LspClient::connect`, unix only) and `clippy::useless_vec` in `src/librarian/derived/worktree.rs`. Four runs: 7 errors, then 1 (a `from_mode` call in the shared `hook` helper, which I had first gated on the wrong test), then 2, then exit 0.

**Fix:** `60cd2553d` gates the unix-only test code with `#[cfg(unix)]` and allows the two cfg-dependent lints where the unix arm uses them. Bug file in `ref`.

**Verified:** clippy exit 0; `scripts/build-windows.sh test --lib -- cli::py::` 34 of 34 under Wine; the Linux gate green on the merged tree. **Not verified:** CI's windows-gnu steps on a head with the fix; a live run on a Windows host; the four gated box tests on Windows. Open as residuals in the `residuals` stream (`docs/trackers/streams/residuals/`).

**Lesson:** a green Wine run of a filter (`cli::py::`) is evidence for the tree it ran on. After the box landed on `experiments` the test target did not compile, and the earlier 34 of 34 said nothing about it.
