---
kind: entry
status: fixed
title: A write on a cold derived index holds the write locks longer than the 5 s wait, so a concurrent write is refused
closed: 2026-12-13
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-13 open -> landed codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
- '2026-12-13 edited:unverified codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
- '2026-12-13 landed -> fixed codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
- '2026-12-13 edited:unverified codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
severity: med
status_since: 2026-12-13
unverified: 'Re-measured once, on one clone of this repository (8,920 files) and a debug binary: two writers on a cold index both succeeded, B after 33 s (it waited for the build lock; before the fix it was refused at 5.1 s). Checked 2026-12-13 by grep, not by run: box flush, box record and trackers apply open no derived index (their files hold no open_fresh, read_fresh or reader call), so they need no warm-up. box migrate --apply opens it inside its lock, through refresh_derived after it moved the files; it is not warmed, because it is a rare operator one-off, and a cold index there builds inside the lock. A codescout call of a librarian write that reads no index (audit_doc_refs with write_baseline) goes through take and builds one needlessly. The memory-with-box route was tested at the lock acquisition, not through a full MCP dispatch.'
---

**Observed:** on an opted-in checkout whose `derived.db` is cold (absent or stale past an incremental refresh), the first `doc` write builds the whole index inside the write call, and so inside both locks it holds for the whole call: the route's project write lock and `.codescout/checkout.lock` (R27). Measured in `docs/research/data/2026-11-24-e6b-derived-writes.txt` (E6b Task 16, release build, `/dev/shm`, a clone of this repository with 7,362 tracked files; n = 3 cold builds and one contention run, on that one checkout): the longest checkout-lock hold was 6707.9 ms, a cold-index derived `append_entry`; the longest on a built index was 1493.8 ms. A concurrent write was refused after 5.05 s by the route's write lock, the default `write_lock_timeout_secs` = 5 (`DEFAULT_WRITE_LOCK_TIMEOUT_SECS`, `src/config/project.rs`).

**Where:** the build runs from `read_fresh` / `open_fresh` (`src/librarian/derived/reader.rs`) inside `Artifact::call` after `acquire_checkout_lock` (`src/librarian/tools/artifact.rs`), on branch `feat/e6b-derived-writes-20261123`, commit `e5f56627d`.

**Expected:** a second writer does not fail because the first one met a cold index. For example, the index is built before the locks are taken, or the build holds only the derived index's own lock.

**Not known:** the hold on other repositories and on disk rather than tmpfs (one checkout, tmpfs only).

## Re-measured 2026-12-13 (HEAD 959c6c3cf, release build of the same day; a clone of this repository, 8,920 tracked files, 11.9k commits, opted in, machine loaded)

- Reproduced. With `derived.db` removed, `codescout call doc update` (writer A) held the project write lock for 11.9 s. A second `update`, started 1 s later, was refused after 5.1 s: `write lock held by codescout-cli call doc.update`, hint "Held for 6s ... retry in a few seconds". The refusal is the project `write.lock` (`write_lock_timeout_secs` = 5), not `checkout.lock`.
- The cold build is slower than first recorded: 16.4, 26.3 and 12.4 s over three runs, refresh `history: Walked, work: Full(NoCheckout)`. A warm run takes 0.18 s.
- Only a cold build is long. An index one commit behind refreshes in 0.39 s (`history: Extended {commits: 1}, work: Incremental {reread: 1}`, three runs). So the trigger is a missing or incompatible `derived.db`: the first write on a checkout, a `PARSER_VERSION` or schema bump, a deleted file.
- Which writes build is not as first written. `doc update` builds it (`write_target`). A later run on the same clone measured `box add`, `box edit`, `box close` and a plain `doc create` at 11.8 to 15.3 s each, all building a cold index. An earlier plain `doc create` on the same clone took 0.14 s and built none; I did not find why. So a warm-up cannot assume a verb reads no index.
- The race the entry asked about is benign by construction. The index has its own `derived.db.build-lock` (`derived/build_lock.rs`, 60 s wait): a second builder waits for the first and then finds the index current. The refresh plans outside the write transaction and re-reads the stored base under `BEGIN IMMEDIATE` (E4b1-R8). A write that lands between a warm-up and the lock costs the later writer an incremental refresh (about 0.4 s), nothing more.
- Lock sites a fix must cover, found by `grep`: the MCP route (`server.rs` `acquire_write_guard_if_writing`, before the tool body; `doc` is no MCP tool, so the route sees it as a `memory` write that names a `box`), `cli::write_lock::take` (about a dozen verbs: `doc move`, `doc augment`, `doc event create`, `box add|supersede|reaffirm|promote|end|rewrite`, `call`) and `take_at` called directly (`box flush`, `box record`, `box migrate`, `trackers apply`). `Artifact::call` is too late for the project lock: it runs inside it.
- Constraint found: `audit-doc-refs --write-baseline` also calls `take` and reads no index, so a warm-up inside `take` for every caller would cost it a needless cold build.

## Fix provenance

- **SHA:** `fb7f764ee200c18199bb4c0d4d1098602f754583` (`experiments`)
- **patch-id:** `7f37eff513f2c58a05bf2e5be80b9121aa383d37`

## Closed

Fixed in fb7f764ee, verified on this tree 2026-12-13.
- `derived::reader::warm` builds the index of an opted-in checkout before the write lock; `cli::write_lock::take` calls it before it waits, and `acquire_write_guard_if_writing` calls it for a `memory` write that names a `box` (`doc` is no MCP tool). `take_unindexed` keeps the baseline write of `audit-doc-refs` free of it.
- Two writers on a cold index, before: A held the lock 11.9 s and B was refused after 5.1 s. After: both exit 0, B after 33 s on a debug build (it waited for the build lock, then wrote).
- Pinned by `warm_*` (reader.rs), `take_builds_a_cold_index_before_it_waits_for_the_lock` and `a_baseline_write_builds_no_derived_index` (write_lock.rs), `a_box_write_builds_a_cold_derived_index_before_it_waits_for_the_write_lock` and `only_a_box_write_builds_the_derived_index_before_the_lock` (workspace_pin_tests.rs). Mutations that turn them red: no warm in `take`, warm in `take_unindexed`, no opt-in check, a panic on a refusal, no warm in the route, warm for every write, warm for every memory write.
- Cost: a first `codescout box` call in a repository builds the index before its lock even when that call reads none (the JSON skeleton view), and logs the refresh at INFO on stderr; `tests/cli_box.rs` now allows exactly that line on stderr.
