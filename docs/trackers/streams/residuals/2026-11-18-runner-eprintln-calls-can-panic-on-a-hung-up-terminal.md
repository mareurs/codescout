---
kind: entry
status: done
title: Runner eprintln! calls can panic on a hung-up terminal
closed: 2026-11-19
created: 2026-11-18
direction: code-mode
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-19 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: src/cli/py/run.rs
status_since: 2026-11-19
---

**What is open:** `eprintln!` panics when stderr is a terminal that has gone away. Only the two lines printed after a run that a signal stopped go through `eprintln_or_lose`. Four other calls do not: `src/cli/py/run.rs:136` and `:151`, `src/cli/py/env.rs:785` and `:804` (lines at `c204a1f66`). Re-review 3 read this in the code; it was not reproduced. One way to hit it: SIGHUP ignored at start, then a `sync` that ends after the hangup. The run then exits 101, or aborts in a release build (`panic = abort`), although the stamp is already written.

**What would close it:** route those four lines through `eprintln_or_lose`, with a pty test that closes the master during a `sync`.

**Closed 2026-11-19 by `106452a11`, merged as `05a85ed15`.** Five stderr lines (the four named and the usage line in `run.rs`, which the entry did not list) and the four stdout lines of `status` and `clean` go through `src/cli/py/out.rs`. stderr is lost whatever the error. stdout loses only `BrokenPipe`: any other error (a full disk) makes the run exit 70 with `writing to stdout`, because `status > file` on a full disk must not report an empty file as a success. Reproduced before the change on the release binary: `codescout py sync extra` with a closed stderr reader exited -6 (SIGABRT), and `status --json` with a closed stdout reader aborted with `failed printing to stdout: Broken pipe`; `status --json > /dev/full` exited 134. Seven tests in `tests/cli_py.rs` (section "output to a stream that is gone"); six failed with exit 101 and one with exit 0 before the change. Each site was put back to the old macro, one at a time: nine mutations on the first version and six on the final one, all killed. Gate green on `106452a11` (11742 Rust tests, 1961 Python tests); Windows clippy `-D warnings` and Wine `cli::py::` (34 of 34) green on `05a85ed15`.

**Differences from the close criterion.** The test closes a pipe (EPIPE), not a pty (EIO). `eprintln!` panics on any error, so the code path is the same, but a pty test was not written. The case of the entry (SIGHUP ignored at start, then a `sync` that ends after the hangup) was not reproduced. The door has the same defect on stdout, and it is not fixed here: [[2026-11-19-codescout-call-drops-every-error-of-its-own-stdout-write-a]].
