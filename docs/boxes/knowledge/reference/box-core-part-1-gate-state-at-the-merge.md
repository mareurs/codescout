---
kind: entry
status: dropped
title: 'Box core part 1: Gate state at the merge'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

On `af7c7c896`: Python, fmt, clippy and the default Rust lane green (12,236 of 12,236). The lean lane had one red, `tools::native_provenance_fence::tests::a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such`, which passed twice when run alone; it failed with `pid … (not running)`, the child had exited before the message was formed (a timing race, not a box change). Two reds before that came from other sessions' code and were handed to their owners (cap-class annotations, `aaa203ea9`; a ledger paragraph, `6bad41921`).

**Part of:** [[box-core-part-1-what-was-deferred-what-costs-what-2026-11-21]]

## Closed

Archived 2026-12-14 at the operator's word. A snapshot of the gate at af7c7c896 on 2026-11-21.
