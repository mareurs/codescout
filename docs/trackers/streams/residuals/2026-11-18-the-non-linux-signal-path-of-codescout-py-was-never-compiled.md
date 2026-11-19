---
kind: entry
status: open
title: The non-Linux signal path of codescout py was never compiled
created: 2026-11-18
direction: code-mode
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: src/cli/py/signals.rs
status_since: 2026-11-18
---

**What is open:** outside Linux the runner forwards every caught signal, because `SI_KERNEL` is relied on only on Linux, so a terminal Ctrl-C reaches the child twice there (stated in the spec's Known limits). The macOS code (`waitid` with a fallback, the libc items) was checked by reading. No darwin target is installed on this host, so it was never compiled.

**What would close it:** `cargo check --target aarch64-apple-darwin` on a host that has the target, or a macOS CI lane, and one pty Ctrl-C run on macOS.
