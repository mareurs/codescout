---
kind: entry
status: done
title: Is codescout box meant to run on Windows? Four commit tests are gated to unix
closed: 2026-11-21
created: 2026-11-18
direction: box
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/issues/archive/2026-11-18-the-windows-lib-test-build-and-clippy-lane-fail-on-unix-only-test-code-in-box-commit-and-three-cfg-dependent-lints.md
status_since: 2026-11-21
---

**What is open:** a product decision. Tests in `src/cli/boxes/commit.rs` call `symlink` and `Permissions::from_mode`. To make the Windows test build compile, four of them are now `#[cfg(unix)]`, and the shared `hook` helper sets the mode on unix only. Those tests did not run on Windows. The commit code runs `git` as a process and quotes paths for a POSIX shell (`quote_path`).

**What would close it:** say whether `codescout box` is supported on Windows. If yes, port the four tests (a hook without a mode bit, a symlink with its privilege check) and run them. If no, say so in `.codescout/harness.md`.

**Owner of the code:** the box session (`codescout-e9`).

**Closed 2026-11-21 (operator: 'ok'):** decided that `codescout box` is supported on Unix and not on Windows for now. The line is in `.codescout/harness.md`, section Platforms (landed at `522a892dc`). The unix-only tests were not ported. Revisit when the Windows run of [[2026-11-18-no-live-run-of-codescout-py-call-doc-and-box-on-windows]] is made.
