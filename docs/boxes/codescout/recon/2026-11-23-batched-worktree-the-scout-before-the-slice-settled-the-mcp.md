---
kind: entry
status: done
title: 'batched-worktree: the scout before the slice settled the MCP route and split-add recording'
closed: 2026-12-24
created: 2026-11-23
entry_kind: win
log:
- '2026-11-23 open created codescout:ef7129b4-315f-48f6-a643-7d5ac9b2c3e3'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Before the slice "batched boxes in a linked worktree" (horizon `2026-11-23-batched-boxes-write-and-flush-in-a-linked-worktree-records`), a peer brief (codescout-74) said the write code was rewritten overnight and asked to check whether a split add in a batched box records every child. The horizon entry also left open what the MCP route does with a batched box. Read at HEAD `282898007`:
- The refusal sites still match the entry: `write.rs:618-619` (`worktree_write_refusal_with` calls `box_write_runs_in_a_worktree`), `run_verb.rs:374` (batched script verbs, refused whatever the gate), `flush.rs:807`; the sweep moved from `pending.rs:239` to `pending.rs:261-262`. The hook still resolves only the main checkout (`box-flush-stop.mjs:55,193`).
- The CLI add records every child of a split: `write.rs` builds `created_rels` from the index path plus each `created["children"][].path`, and `record_or_commit(Writes::Created)` writes one record per path (`record.rs:126`, `record_all`). The `**Part of:**` rewrite of each child happens before the record, so the recorded `post` blob holds it. No test covers a split add in a batched box.
- The MCP route never records and never commits a box write, by design: `box_add` answers `"committed": false` and tells the agent to commit with git (`src/memory/intent/boxes.rs:154-219`). So lifting the batched refusal on that route needs only `box_write_runs_in_a_worktree`.
- E6b (`feat/e6b-derived-writes-20261123`, not merged) touches only `src/cli/boxes/door.rs` in the box code, so it does not collide with `box_write_runs_in_a_worktree`.

**What I did:** Kept the slice's plan; added two items: a test that a split add in a batched box records the index and every child, and a gate check at `run_verb.rs:374` (today it refuses batched script verbs without asking the gate, and unbatched script verbs have no worktree refusal at all).

**Worth keeping:** Without the scout the slice would have added batch recording to the MCP route (it records nothing for any box) or written a fix for split-child recording that already works; both would have touched files that S1 and the lenient box API rewrote overnight.

## Closed

The work it describes has ended. Scout for a slice that has landed. (docs/boxes horizon 2026-11-23-batched-boxes-write-and-flush-in-a-linked-worktree-records (status adopted; live probe residual done))
