---
kind: entry
status: inbox
title: A with-slot.sh build that starts above the memory floor is stopped by earlyoom 35 minutes in, and its work is lost
created: 2026-12-26
entry_kind: friction
log:
- '2026-12-26 inbox created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: med
status_since: 2026-12-26
---

**What happened:** `scripts/with-slot.sh sh -c "cargo test --lib <name> ..."` waited for a slot, passed the memory floor and compiled the lib test for 35 minutes. Then memory and swap both fell under 5 % and earlyoom sent SIGTERM to its rustc (journal 2026-12-26 02:40:36, VmRSS 3272 MiB). Cargo reports only `could not compile codescout (lib test)` with `sccache: Compile terminated by signal 15` above it. Five codescout compiles ran seven minutes earlier (1.3 to 2.6 GB each).

**What I did:** read the earlyoom journal, then started the run again with a wait for 8 GB available and a retry when the output names signal 15.

**Worth keeping:** this is the case that [[2026-12-20-with-slot-sh-starts-a-compile-with-no-memory-check-earlyoom]] names as not covered. The floor is read once, before the lease. Possible helps: name earlyoom as the cause when a build ends by signal 15, and one retry after the floor holds again.
