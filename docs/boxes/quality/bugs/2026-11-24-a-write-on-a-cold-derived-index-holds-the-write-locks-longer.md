---
kind: entry
status: open
title: A write on a cold derived index holds the write locks longer than the 5 s wait, so a concurrent write is refused
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: med
status_since: 2026-11-24
---

**Observed:** on an opted-in checkout whose `derived.db` is cold (absent or stale past an incremental refresh), the first `doc` write builds the whole index inside the write call, and so inside both locks it holds for the whole call: the route's project write lock and `.codescout/checkout.lock` (R27). Measured in `docs/research/data/2026-11-24-e6b-derived-writes.txt` (E6b Task 16, release build, `/dev/shm`, a clone of this repository with 7,362 tracked files; n = 3 cold builds and one contention run, on that one checkout): the longest checkout-lock hold was 6707.9 ms, a cold-index derived `append_entry`; the longest on a built index was 1493.8 ms. A concurrent write was refused after 5.05 s by the route's write lock, the default `write_lock_timeout_secs` = 5 (`DEFAULT_WRITE_LOCK_TIMEOUT_SECS`, `src/config/project.rs`).

**Where:** the build runs from `read_fresh` / `open_fresh` (`src/librarian/derived/reader.rs`) inside `Artifact::call` after `acquire_checkout_lock` (`src/librarian/tools/artifact.rs`), on branch `feat/e6b-derived-writes-20261123`, commit `e5f56627d`.

**Expected:** a second writer does not fail because the first one met a cold index. For example, the index is built before the locks are taken, or the build holds only the derived index's own lock.

**Not known:** the hold on other repositories and on disk rather than tmpfs (one checkout, tmpfs only).

## Re-measured 2026-12-13 (HEAD 959c6c3cf, release build of the same day; a clone of this repository, 8,920 tracked files, 11.9k commits, opted in, machine loaded)

- Reproduced. With `derived.db` removed, `codescout call doc update` (writer A) held the project write lock for 11.9 s. A second `update`, started 1 s later, was refused after 5.1 s: `write lock held by codescout-cli call doc.update`, hint "Held for 6s ... retry in a few seconds". The refusal is the project `write.lock` (`write_lock_timeout_secs` = 5), not `checkout.lock`.
- The cold build is slower than first recorded: 16.4, 26.3 and 12.4 s over three runs, refresh `history: Walked, work: Full(NoCheckout)`. A warm run takes 0.18 s.
- Only a cold build is long. An index one commit behind refreshes in 0.39 s (`history: Extended {commits: 1}, work: Incremental {reread: 1}`, three runs). So the trigger is a missing or incompatible `derived.db`: the first write on a checkout, a `PARSER_VERSION` or schema bump, a deleted file.
- Not every write builds. A plain `doc create` reads no index (it passed in 0.14 s on a cold checkout; only a create that claims an owned entry prefix reads it, `refuse_taken_prefixes_in_index`). `update`, `append_entry` and `event_create` read it through `write_target`.
- The race the entry asked about is benign by construction. The index has its own `derived.db.build-lock` (`derived/build_lock.rs`, 60 s wait): a second builder waits for the first and then finds the index current. The refresh plans outside the write transaction and re-reads the stored base under `BEGIN IMMEDIATE` (E4b1-R8). A write that lands between a warm-up and the lock costs the later writer an incremental refresh (about 0.4 s), nothing more.
- Lock sites a fix must cover, found by `grep`: the MCP route (`server.rs` `acquire_write_guard_if_writing`, before the tool body), `cli::write_lock::take` (about a dozen verbs: `doc move`, `doc augment`, `doc event create`, `box add|supersede|reaffirm|promote|end|rewrite`, `call`) and `take_at` called directly (`box flush`, `box record`, `box migrate`, `trackers apply`). `Artifact::call` is too late for the project lock: it runs inside it.
- Constraint found: `audit-doc-refs --write-baseline` also calls `take` and reads no index, so a warm-up inside `take` for every caller would cost it a needless cold build.
