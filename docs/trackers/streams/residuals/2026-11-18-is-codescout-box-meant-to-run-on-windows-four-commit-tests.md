---
kind: entry
status: open
title: Is codescout box meant to run on Windows? Four commit tests are gated to unix
created: 2026-11-18
direction: box
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/issues/archive/2026-11-18-the-windows-lib-test-build-and-clippy-lane-fail-on-unix-only-test-code-in-box-commit-and-three-cfg-dependent-lints.md
status_since: 2026-11-18
---

**What is open:** a product decision. Tests in `src/cli/boxes/commit.rs` call `symlink` and `Permissions::from_mode`. To make the Windows test build compile, four of them are now `#[cfg(unix)]`, and the shared `hook` helper sets the mode on unix only. Those tests did not run on Windows. The commit code runs `git` as a process and quotes paths for a POSIX shell (`quote_path`).

**What would close it:** say whether `codescout box` is supported on Windows. If yes, port the four tests (a hook without a mode bit, a symlink with its privilege check) and run them. If no, say so in `.codescout/harness.md`.

**Owner of the code:** the box session (`codescout-e9`).
