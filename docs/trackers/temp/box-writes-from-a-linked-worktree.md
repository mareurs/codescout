---
id: b2abe3751b71a4ff
kind: tracker
status: draft
title: 'Box writes from a linked worktree: what the memory move into boxes needs'
tags:
- memory
- box
- worktree
- temp
topic: memory-architecture
---

# Box writes from a linked worktree: what the memory move into boxes needs

**Temporary.** This tracker holds one open question for a separate session. When the question is decided, the answer goes into the proposal `[[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]]` (an amendment, or a decision in the `adr` box), and this file is archived.

**Evidence log:** [[knowledge-log-memory-architecture-session-log]] (`docs/trackers/memory-architecture-session-log.md`), F-1 to F-4.

## Why it matters

The proposal moves repo memories from topics (`.codescout/memories/`) into box entries. Step S1 says: "First solve the box write refusal in a linked worktree, because a topic write works there today." After step S5, a session in a linked worktree that learns a law could no longer save it the way it saves a topic today. S1 and S1.5 do not need the answer (they can run in the main checkout). The cutover that makes the boxes the only write target (S3 to S5) needs it.

## What the code does today (verified 2026-11-23)

- The MCP route refuses: `refuse_box_write_in_a_worktree` (`src/tools/memory/intent.rs:489-517`). Introduced by `724226548` (2026-11-19, "box writes refuse in a linked worktree", [[capability-proposals:CAP-14]]).
- The CLI refuses too: the core card says "A linked worktree refuses writes." (`src/cli/boxes/core.rs:156`), and `src/main.rs:245` says "A box write is refused in a linked git worktree." The worktree test is `boxes::linked_worktree`, shared by both routes.
- **Why it refuses** (the doc comment of `refuse_box_write_in_a_worktree`): the `doc` tool resolves a box key to the main checkout's readme and an entry id to the main checkout's file. Its `update` writes a fork of that file into the worktree, and the worktree's copy is replaced by the main body. The box is listed from the main checkout's folder, so it never shows an entry that `add` filed under the worktree. A box entry written from a worktree is not reachable from the next call.
- **The remedy today:** repeat the call with `workspace="<main checkout>"`. The entry is written in the main checkout (and committed there when the readme says `commit: new-entries`). Box reads work from the worktree.
- A topic write from a worktree goes to the worktree's own `.codescout/memories/` (the `primary` dir of `MemoryReadDirs`, `src/tools/memory/mod.rs:563-572`) and reaches the main checkout through the merge.

## How often it happens (usage.db, 2026-10-24 to 2026-11-23)

- The box write refusal: 2 `call:box` rows, in 1 session. No `memory` row with the refusal text.
- `memory` writes (`write`, `add`, `edit`) from a project root under a worktree path: 0. `memory` calls with a `box` from such a root: 0.
- Limit: 456 `memory` rows have no `input_json`, and the root test is the substring `worktree` in `project_root`.

So today the refusal is rare, and topic writes from worktrees are not used either. The question is whether the cutover makes it common, for example when subagents in worktrees are asked to save what they learn.

## Related open bugs

- `2026-11-22-bug-in-a-worktree-session-doc-find-lists-the-main-checkout-s` (in a worktree session, `doc(find)` lists the main checkout's ids, and `doc(update)` with those ids writes a fork).
- `2026-11-22-after-merge-worktree-a-main-ledger-carries-the-shadow-s` (after `merge_worktree`, a main ledger carries the shadow's `worktree_fork` event).
- Residual `2026-11-22-the-box-domain-module-memory-intent-boxes-depends-on-the-cli`, point 3: `DocDoor.root()` is the worktree on the CLI route and the main checkout on the MCP route.

## Options to explore

| Option | What | Gained | Lost / risk |
|---|---|---|---|
| A. Route to main | A box write from a worktree goes to the main checkout, as the pin does, without the agent asking; the answer says where it wrote. | One correct reading for repo-wide knowledge: a law learned anywhere is in force at once. Small change. | It writes and commits in the main checkout, which other sessions share (shared index, `docs/conventions/shared-checkout-commit-sequence.md`). The entry is not on the worktree's branch. Wrong for a work-stream entry that belongs to the branch. |
| B. Real worktree writes | The box lists entries from the worktree's folder, `doc` stops forking the main file, and the merge brings the entries in. | Box entries behave like topics and like code: on the branch, reviewed with it. | Touches the identity and catalog layer (`doc` resolution, `worktree_fork` events, the two bugs above). Large. |
| C. Keep the refusal | The agent pins to main by hand, as today. | No change. | Each worktree session pays one refused call, and a subagent may give up instead of re-sending. |
| D. Split by box | A per-box readme key decides: repo-wide boxes (laws) route to main (A); work-stream boxes stay on the branch (B) or refuse (C). | Each box gets the reading that fits it. | One more schema key; two behaviours to teach. |

## Questions for the exploring session

1. After S5, who writes memories from worktrees: the main agent, subagents, or both? How many worktree sessions run per week (the `.worktrees/` and `.codex/worktrees/` roots in `usage.db`)?
2. Is "a law is in force at once, on every branch" the wanted meaning, or must a law wait for its branch to merge?
3. For option A: can a write in the main checkout from a worktree session commit only its own file (pathspec commit) without touching a peer's staged paths?
4. For option B: what is the smallest change to `doc` resolution that stops the fork? Does it close the two bugs above?
5. Is option D worth a schema key, or is A for every box enough?

## Exit

This tracker ends when one option is decided and recorded against the proposal. Then set `status: archived` and move it out of `temp/`.
