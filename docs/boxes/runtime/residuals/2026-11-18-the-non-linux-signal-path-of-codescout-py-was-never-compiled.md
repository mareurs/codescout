---
kind: entry
status: blocked
title: The non-Linux signal path of codescout py was never compiled
created: 2026-11-18
direction: code-mode
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-21 open -> blocked codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-12-28 edited:revisit_by codescout:996d5de0-d8b4-4216-b8f1-23edf8a252b7'
revisit_by: 2027-01-31
source: src/cli/py/signals.rs
status_since: 2026-11-21
---

**What is open:** outside Linux the runner forwards every caught signal, because `SI_KERNEL` is relied on only on Linux, so a terminal Ctrl-C reaches the child twice there (stated in the spec's Known limits). The macOS code (`waitid` with a fallback, the libc items) was checked by reading. No darwin target is installed on this host, so it was never compiled.

**What would close it:** `cargo check --target aarch64-apple-darwin` on a host that has the target, or a macOS CI lane, and one pty Ctrl-C run on macOS.

**Blocked 2026-11-21 (operator: 'alege', the session chose):** waits for a host with the darwin target, or a macOS CI lane, and for a push if the lane is CI. `revisit_by` 2026-12-21 is 30 days, a date the session picked.

## Now

Checked 2026-12-28: still open, and the operator moved the date to 2027-01-31. CI runs on `master`, `experiments` and pull requests only. Its last run on `experiments`, 2026-12-26, was on `26d78b73d`, a head without `src/cli/py/`, so no Windows or macOS lane has compiled this code yet. A push to `experiments` or a pull request gives the first reading.
