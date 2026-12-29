---
kind: entry
status: accepted
title: First checkout keeps the bare memory name; a second directory gets name~<path hash>
confidence: high
created: 2026-12-29
entry_kind: decision
log:
- '2026-12-29 accepted created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-29
anchors:
- src/memory/checkout.rs#checkout_keys sha256:0cd169d1234644b4cf23d0717ea4256aceb590096b36a03f10f3d82a37fbf144
- src/memory/checkout.rs#NameOwners sha256:ce245385e718ca590cfed62cc0b0d24d21fd98f737502bad1cf452c2c77c7e04
---

**Decision:** In a shared semantic memory store, the first checkout that mutates memory points under a project or workspace-member name owns that name and keeps the bare key, while any second checkout sharing that name receives `<name>~<8 hex of its path hash>` and preserves that split key permanently.

**Scope:** Shared semantic memory stores on one machine (Qdrant via `<data dir>/codescout/memory-owners`, and a shared `CODESCOUT_SQLITE_DIR` via records inside that directory), covering topics, remembered facts, linked worktrees (`<name>~<hash>@<wt>` for both roots and workspace members), recall conflict hints, `index --verify`, and `migrate-memories --in-place`. Not covered: default per-project `sqlite-vec` directories (already isolated per checkout), or a single Qdrant instance shared across multiple machines.

**Context (2026-12-29):** Fixes [[2026-12-29-two-projects-with-the-same-id-share-their-memory-points-a]]. Chosen over the refusal proposal [[2026-12-29-one-name-has-one-owner-directory-memory-points-follow-the]] because 13 names on a measured machine belonged to unrelated directories (mostly common workspace-member names such as `core`, `ui`, `web`), so refusing writes would force frequent renames. Two conditions were required and met before merge (`05c8e31ea`, commits `0866be2e4`, `707d1dcfe`, `1be6a5327`): an independent review before merge (2 Opus passes + live Qdrant container E2E), and `migrate-memories --in-place` never copies the `preferences` bucket (`preferences_not_copied`). When no memory-owner record exists yet, the existing code-index owner (`src/retrieval/index_owner.rs`) has priority.

**Alternatives considered:**
- *Refuse the second checkout and require renaming (`[[2026-12-29-one-name-has-one-owner-directory-memory-points-follow-the]]`).* Lost because common member names collide frequently across unrelated workspaces.
- *Key every project by path hash from day one.* Lost because it requires migrating all existing single-owner points and breaks existing keys for projects that have no collision.
- *Random id file under `.codescout/`.* Lost because a committed file reintroduces collisions across clones while an ignored file breaks across fresh clones and copies.

**Consequences:**
- Now easier: single-owner projects need zero migration; two projects or workspace members with the same name never overwrite or read each other's points; `migrate-memories --in-place` refreshes topics from files and copies pre-split facts once (`copied`) without deleting any point from the owner.
- Now harder / known limits:
  - Pre-split remembered facts carry no writer path, so `copied` may include facts written by the owner, and there is no flag yet to decline copying them (wrong facts must be forgotten by hand).
  - Before any checkout has claimed a name, a `forget` or topic delete in one project can still remove the other's legacy point.
  - Moving or renaming a split checkout changes its path hash and gives it a new key, leaving later facts under the previous split key (no move-points command yet).
  - Two first writers arriving in the exact same instant can both receive the bare name for that single call.
  - The owner's `index --verify` reports the other checkout's pre-split topics as orphans; run `migrate-memories --in-place` in the split project first, then delete those orphans from the owner.

**Change scenarios absorbed:** Two workspaces with identically named members (`core`, `svc`, `web`), standalone project colliding with a workspace member, linked worktrees of a split checkout (root and member), and disappearance of the original owner directory (the split checkout keeps its recorded split key).

**Revisit-when:** A split project needs to be moved/renamed without losing remembered facts (add a key-move command), callers need a flag to decline copying pre-split facts during `migrate-memories --in-place`, or one Qdrant store is shared across multiple hosts.

**Evidence:** `src/memory/checkout.rs` (`checkout_keys`, `NameOwners`, `CheckoutKeys::claim`), `src/agent/mod.rs` (`checkout_keys_and_dir`), `src/migrate/memories.rs`, `src/main.rs` (`MigrateMemories`), `tests/memory_name_owners.rs`, merge `05c8e31ea`.

## Relations

**Relates to:** [[2026-12-29-one-name-has-one-owner-directory-memory-points-follow-the]]

**Relates to:** [[2026-12-29-two-projects-with-the-same-id-share-their-memory-points-a]]
