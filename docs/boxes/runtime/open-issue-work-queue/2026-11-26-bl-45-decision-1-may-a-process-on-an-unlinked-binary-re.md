---
kind: entry
status: done
title: 'BL-45: Decision 1: may a process on an unlinked binary re-index?'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-45
**Task:** Decision 1: may a process on an unlinked binary re-index? Direction 2 of the zombie-server bug, corrected — refuse BEFORE the embed pass, not at the sidecar write
**Status:** done
**Status note:** **done** — `22f8b8d5`, patch-id `fd2c453b…`. Hard refusal as a `RecoverableError` naming `/mcp`; `guard_stale_binary` guards both `sync_project` and `sync_worktree` ahead of the embed pass; 5 tests, wiring mutation-checked; live from the 2026-08-29 rebuild
**Bug:** [[2026-08-26-zombie-servers-on-deleted-binaries-stamp-stale-config-into-shared-state]]
**Phase:** 1

### BL-45 — Decision 1: may a process on an unlinked binary re-index?

**Status:** done — the decision was taken and shipped: `22f8b8d5`, patch-id `fd2c453b…`. `guard_stale_binary` refuses **before the embed pass** (not at the sidecar write, the inversion this entry identified) on both `sync_project` and `sync_worktree`; hard refusal as a `RecoverableError` naming `/mcp`; 5 tests, wiring mutation-checked; live from the 2026-08-29 rebuild. The prose below predates the decision and states the question it answered — read it as history, not as an open ask.

**Valid:** dated 2026-08-29

**Rests on:** `docs/issues/archive/2026-08-26-zombie-servers-on-deleted-binaries-stamp-stale-config-into-shared-state.md` § *Re-costed 2026-08-28 — direction 2 is INVERTED at one of its two call sites*.

Direction 2 of the zombie-server bug, as drafted, refuses the **sidecar write**. That is
inverted at the main sync path: the vectors are already in the store by then, so refusing
destroys the evidence and keeps the damage. The corrected shape refuses **before the embed
pass** — decline to re-index, not decline to record.

The detector already ships: `exe_is_deleted()` and `WriterProvenance.exe_deleted` in
`src/retrieval/index_state.rs`. Only the policy is missing.

**Ordering re-verified independently 2026-08-29**, and the bug file's evidence table needs
one correction. It attributes the vector write to `sync.rs:904`, but line 904 is
`flush_pending` inside **`sync_worktree`**, not the main path. On the `sync_project` path
the vectors land *inside* `stream_index` (its own `flush_pending` calls at `sync.rs:620`
and `:626`), which is invoked at `sync.rs:1017`; the sidecar write is at `sync.rs:1065`,
gated by `opts.record_index_state` at `:1056`. The conclusion is unchanged and slightly
strengthened — vectors still precede the sidecar write — but the cited line belongs to the
other call site.

The two call sites do genuinely disagree on ordering, as the bug file says:
`sync_worktree` writes its sidecar at `sync.rs:839`, **before** `flush_pending` at `:899`
and `:904`. So no single rule at the writer is correct for both.

**Implementation constraint.** `exe_deleted` is `Option<bool>`, where `None` means "could
not tell" (non-Linux, where `/proc/self/exe` does not exist). The gate must fire only on
`Some(true)`. Reading `None` as deleted would make every non-Linux platform refuse to
index — the field's own doc comment states this rule.

**Decided 2026-08-29 by the operator: refuse.** A process on an unlinked binary
declines to re-index and returns a `RecoverableError` naming the remedy — if the
index is genuinely needed, the operator restarts the MCP server. The strict
option was chosen over the narrower config-divergence gate and over
warn-and-proceed, with the cost understood: on this host it stops 6 of 8 running
servers from indexing, and because a rebuild invalidates every running server
instantly, that cost lands on every `cargo rb`.

**Implemented the same session.** `guard_stale_binary(exe_deleted: Option<bool>)`
in `src/retrieval/sync.rs`, called as the first statement of BOTH indexing paths
— `sync_project` (ahead of the index lock) and `sync_worktree` (ahead of the
dirty-set sidecar). Wiring both is the point: the two disagree on sidecar
ordering, so a guard at the writer could never be correct for both, and a zombie
barred from one path must not simply take the other.

A `writer: Option<WriterProvenance>` seam was added to `SyncOpts` and to
`sync_worktree`, documented as a test seam alongside the existing
`index_lock_dir` one: detection reads this process's own `/proc/self/exe`, which
a test cannot make say "deleted" without unlinking the running test binary.
`None` is every production caller.

Five tests: three on the policy (`Some(true)` refuses; `Some(false)` and `None`
do not — `None` separately, because it means "could not tell" on non-Linux and
reading it as deleted would refuse to index on every such platform), and one
wiring proof per path asserting the refusal precedes even the index-lock
acquisition.

**The wiring test was mutation-checked, not assumed.** It went from compile
error straight to green, so it had never been observed to fail for a behavioural
reason — the vacuous-assertion shape. Replacing the call with
`let _ = guard_stale_binary(...)` made it fail with exactly the symptom its doc
comment predicts, `Ok(SyncReport { added: 0, .. })`; then restored.

**Gate:** `cargo fmt`, `cargo clippy --workspace --all-targets --features
local-embed -- -D warnings`, and `cargo check --no-default-features` all clean;
full `cargo test` 4642 passed / 2 failed, both failures in two peer sessions'
uncommitted files (`crates/codescout-embed/src/remote.rs` and
`src/tools/read_file.rs`), neither in the three files this change touches. The
clippy gate earned its keep here: `src/bin/sync_project.rs` builds `SyncOpts`
exhaustively, and only `--all-targets` reaches a bin target.

**Known hazard, not yet addressed.** `writer: None` means live detection, so a
running test process whose binary is replaced by a concurrent rebuild would read
its own exe as deleted and its sync tests would begin refusing. Did not occur in
this run, but three sessions sharing one checkout is the shape that would
trigger it.
**Shipped `22f8b8d5` on `experiments`**, patch-id
`fd2c453bfd381f63cd8fb6f773efdab30551feed`. The pair is recorded once, at fix time, because an
`experiments` SHA orphans on the next rebase while the patch-id is a content hash of the diff and
survives both rebase and cherry-pick — so nothing is owed later and no session has to reconcile a
promotion path.

**Live from the 2026-08-29 rebuild.** One consequence worth stating plainly, since it changes the
ordinary edit-build loop: from the *next* `cargo rb` onward, this and every other already-running
server will decline to re-index until restarted. That is the decision working, not a regression.
Reads and navigation are unaffected — only indexing refuses.
