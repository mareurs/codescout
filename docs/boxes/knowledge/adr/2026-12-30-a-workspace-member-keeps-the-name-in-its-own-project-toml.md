---
kind: entry
status: accepted
title: A workspace member keeps the name in its own project.toml; codescout names the edit when the workspace id differs
anchors:
- src/workspace.rs#TwoNames sha256:54e1468befe60e5fa5d552fe251076c15a7b88ad8d5cd2be0eb3a424a26885b7
- src/agent/mod.rs#Agent/server_at_holds_topic sha256:57a6fc067348b95a38015a2175788e2bb9b88bfdabd7e0e62771184cac5ef116
confidence: high
created: 2026-12-30
entry_kind: decision
log:
- '2026-12-30 accepted created codescout:01f58610-aac5-477d-b2ef-36a7ca1a0366'
- '2026-12-30 accepted confirmed codescout:23ebf271-0dae-44c6-84d9-49b01ea1e10e'
status_since: 2026-12-30
---

**Decision:** A directory opened as a root keeps the name in its own `project.toml`, also when a workspace above lists it under another id. Where codescout knows both, it says so and names the edit that makes them one; it never picks a key for the user.

**Scope:** Semantic memory points and the code index of workspace members whose id is not their name, a member inside a linked worktree included: its name comes from its own directory in that worktree, and both its memory keys end in `@<worktree>`. Not covered: a directory that two parents list under two ids. The root of a linked worktree has one key, because it takes the name of its main checkout; where codescout finds no main checkout (a bare repository, a submodule) it takes its own name, like any directory. In a linked worktree without a `workspace.toml` of its own, the CLI does not find the workspace (`member_in`), so `index --verify` and `migrate-memories` give no note there; a delete by id through the workspace's server warns.

**Context (2026-12-30):** A server started in the member's directory files under the name; the workspace's server, `codescout index`, `migrate-memories` and the dashboard file under the id ([[2026-12-29-a-declared-workspace-member-whose-id-differs-from-its]]). On the measured machine 9 members had two names. The operator chose this on 2026-12-29. The verdict of `docs/issues/archive/2026-10-31-the-cli-index-keys-a-declared-member-by-its-directory-name-not-its-declared-id.md`, that opening a directory does not look for a parent, stays.

**Alternatives considered:**
- *The declared id is the key everywhere.* Lost: onboarding writes each discovered project into `workspace.toml`, so a parent could change the key of a repository below it; an unreadable `workspace.toml` reads as absent, so the key could move with no message; remembered facts would stay behind, because `uncopied_facts` copies only after a name split.
- *The name is the key everywhere.* Lost: it undoes the fix of 2026-10-31, and common directory names collide.
- *Keep the name beside `member_id`.* Lost: `TwoNames::of` reads it when asked, so no copy can go stale.

**Consequences:**
- Now easier: `index --verify` and `migrate-memories` answer with `two_names`; a memory delete by id warns, with the call that removes it, when a point stays where a server in the member's directory files it; after the edit both sides use one key.
- Now harder: the user edits one file per member (and one per linked worktree when git does not track the file), and until then two keys stay. What is filed under the old name stays in the store (`<name>@<worktree>` too): topics come back from their files, remembered facts must be remembered again. A delete by a server in the member's directory does not look under the id, because that server does not know it. With sqlite-vec and no shared `CODESCOUT_SQLITE_DIR` each directory has a store of its own, so one name does not join the memory points there.

**Change scenarios absorbed:** A parent is onboarded, removed or broken; two parents list one directory; another project owns the name.

**Revisit-when:** A member with remembered facts must change its name (add a move command), or the note appears often for members that nobody configured.

**Evidence:** `src/workspace.rs` (`TwoNames`), `src/agent/mod.rs` (`server_at_holds_topic`), `src/tools/memory/mod.rs` (`remove_cross_embedded_memory`), `src/tools/semantic/index.rs` (`IndexVerify`), `src/main.rs` (`MigrateMemories`); tests `declared_member_whose_id_is_not_its_name` and `tests/memory_name_owners.rs`.
