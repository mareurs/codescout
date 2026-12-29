---
kind: entry
status: dropped
title: 'One name has one owner directory: memory points follow the owner record of the code index'
closed: 2026-12-29
confidence: med
created: 2026-12-29
entry_kind: proposal
log:
- '2026-12-29 proposed created codescout:11524cc6-514a-433f-9da3-1e332885a596'
- '2026-12-29 proposed -> dropped codescout:11524cc6-514a-433f-9da3-1e332885a596'
status_since: 2026-12-29
---

**Decision (proposed):** One name has one owner directory on a machine, for memories as for the code index. A second project with the same name does not read or write the memory points of the first: it is told who owns the name and to take another. The key stays the project name or the member id, so no stored point moves.

**Experiments:** On a build with Qdrant and a private `XDG_DATA_HOME`, two directories A and B with one name: write topic `t` and remember one fact in A, then do the same in B. Repeat with a workspace member against a standalone project, and with a linked worktree of A.

**Decides when:** all of these hold.
- After B's calls, A's points are byte-identical to before.
- B's topic file is written, and the answer names A and the remedy. B's `remember` is refused.
- A read by meaning in B returns no point of A. `index --verify` in B gives no advice to delete.
- After B takes another name and runs `migrate-memories --in-place`, its topics are found by meaning.
- The worktree of A works as today.

**Scope:** The semantic memory points in the shared Qdrant store: topics (`structured`) and remembered facts. Not covered: a sqlite-vec store (one for each checkout), a store that several machines share, topic files.

**Context (2026-12-29):** Fixes [[2026-12-29-two-projects-with-the-same-id-share-their-memory-points-a]].
- `checkout_keys` makes the key from the name alone, and `point_id_for` hashes key, bucket and title. The last writer wins.
- The code index had the same defect. It kept its key and got an owner record (`src/retrieval/index_owner.rs`): `claim` before a write, `other_owner` before a read.
- Measured on one developer machine, 523 points under 84 keys: 149 points (28%) are remembered facts with no file, so nothing can rebuild them.
- 13 names there belong to two or more unrelated directories that hold memories, backups and eval copies left out. Most are member names such as `core`, `ui`, `web`. In 1 of the 13, two projects have points today.
- 13 of the 84 keys already have an index-owner record. In all 13 the recorded owner is the directory whose topic files match the points.

**Design:**
1. One registry. Memory uses the record of the code index, so a name cannot have one owner for code and another for memories. The semantic anchors of a memory already read the code index under the same name.
2. One seam. `Agent::checkout_keys_and_dir` resolves the name and the directory for every memory call of the server. It also returns the other owner, if there is one. In a linked worktree it asks for the main key with the directory in the main checkout (`main_twin`), also for a member. `Commands::MigrateMemories` in `src/main.rs` calls `checkout_keys` itself and must use the same check.
3. What each call does when another directory owns the name:

| Call | Answer |
|---|---|
| `write`, `add`, `edit`, `drop` | the file is written; the point is not; a warning names the owner and the remedy |
| `remember` | refused, because the fact has no file and would be lost |
| `read` with `query`, `recall` | no hits, and the owner is named |
| `delete` | the file goes; the owner's point stays |
| `forget` | refused |
| preferences in the system prompt | left out |
| `index --verify` | says who owns the name; no orphan list |
| `migrate-memories --in-place` | refused |

4. The first write of a memory claims a name that has no record. A read never claims. An owner directory that no longer exists loses the name, as today.
5. `claim` reads and then writes with no lock of its own; `sync_project` holds the index lock around it. A memory write does not, so the record must be created with `create_new`.
6. The remedy is one line: another `name` under `[project]`, or another `id` for a member in `workspace.toml`. Then `migrate-memories --in-place` files the topics under the new name.

**Migration:** none for a name with one user. For a name that two projects use today, a person decides who keeps it before the release; without that, the first to write gets it. The renamed project gets its topics back from its files. Its old points stay under the old name and show there as orphans, to delete by hand. Its remembered facts stay under the old name too, because a point does not say which directory wrote it.

**Alternatives considered:**
- *A key from the directory path.* Isolates without a question. Lost: a moved or renamed directory gets a new key and its remembered facts are not found again; all points need a mapping from name to directory, and some names have no directory any more.
- *A random id in a file under `.codescout/`.* Survives a move. Lost: a committed file is copied by every clone, which is the collision again; an ignored file is copied by `cp -r` and is lost by a fresh clone. It needs the same migration.
- *The owner keeps the name, a second directory gets `name~<hash of its path>`.* **Open, and built in parallel** on the branch `memory-key-isolation` (seen 2026-12-29, not merged). No refusal and no rename, so the 12 shared member names just work. A first reading here rejected it because the second key would change when the owner's directory goes away. That does not hold for the branch: it records the split key and keeps it. What stays against it: a second project that moves gets a new key and loses sight of its later facts; its migration copies facts from before the split, and some of them can be the owner's; it is more code. The operator chooses between this and the decision above.
- *Member keys as `<workspace>/<member>`.* Removes most of the 13. Lost for now: it moves every member's points, code index included, and two workspaces with one name still collide.

**Consequences:** now easier: no project can replace or read the memories of another on one machine, `index --verify` no longer advises to delete live memories of another project, and code and memories follow one rule. Now harder: two workspaces with a member `core` need one rename before the second has memory search; a memory write can now also decide who may index a name; a project that has facts loses sight of them when it is renamed.

**Change scenarios absorbed:** a copied fixture or a clone with the same name; two workspaces with members of one name; a second kind of data in the shared store, which can ask the same registry.

**Revisit-when:** refusals for member names become frequent (then the member key, for code and memories in one move), a project with facts must be renamed (then a command that moves points by name), or one Qdrant serves several machines.

**Evidence:** `src/memory/checkout.rs` `checkout_keys`; `src/retrieval/memory_payload.rs` `point_id_for`; `src/agent/mod.rs` `checkout_keys_and_dir`; `src/retrieval/index_owner.rs` `claim`, `other_owner`; `src/retrieval/sync.rs` `sync_project`. Nothing is built.

## Closed

Not chosen, 2026-12-29. The choice is the split key: the owner keeps the name and a second directory gets `name~<hash of its path>`, built on the branch `memory-key-isolation`. Reason: 13 names on the measured machine belong to unrelated directories, most of them common member names, so a refusal would ask for a rename often. Two conditions: an independent review before the merge, and the migration does not copy the `preferences` bucket. The measurements above stay valid; the decision entry comes with the code.
