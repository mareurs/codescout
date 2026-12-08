---
kind: entry
status: open
title: A write on a cold derived index holds the write locks longer than the 5 s wait, so a concurrent write is refused
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: medium
status_since: 2026-11-24
---

**Observed:** on an opted-in checkout whose `derived.db` is cold (absent or stale past an incremental refresh), the first `doc` write builds the whole index inside the write call, and so inside both locks it holds for the whole call: the route's project write lock and `.codescout/checkout.lock` (R27). Measured in `docs/research/data/2026-11-24-e6b-derived-writes.txt` (E6b Task 16, release build, `/dev/shm`, a clone of this repository with 7,362 tracked files; n = 3 cold builds and one contention run, on that one checkout): the longest checkout-lock hold was 6707.9 ms, a cold-index derived `append_entry`; the longest on a built index was 1493.8 ms. A concurrent write was refused after 5.05 s by the route's write lock, the default `write_lock_timeout_secs` = 5 (`DEFAULT_WRITE_LOCK_TIMEOUT_SECS`, `src/config/project.rs`).

**Where:** the build runs from `read_fresh` / `open_fresh` (`src/librarian/derived/reader.rs`) inside `Artifact::call` after `acquire_checkout_lock` (`src/librarian/tools/artifact.rs`), on branch `feat/e6b-derived-writes-20261123`, commit `e5f56627d`.

**Expected:** a second writer does not fail because the first one met a cold index. For example, the index is built before the locks are taken, or the build holds only the derived index's own lock.

**Not known:** the hold on other repositories and on disk rather than tmpfs (one checkout, tmpfs only), and whether building before the lock races with the write it precedes.
