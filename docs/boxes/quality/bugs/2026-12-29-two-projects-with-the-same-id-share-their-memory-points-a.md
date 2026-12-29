---
kind: entry
status: fixed
title: 'Two projects with the same id share their memory points: a write or an in-place refresh of one replaces the text of the other'
anchors:
- src/memory/checkout.rs sha256:5ab970c2022d92847ab57865db353a354f9ef4aea90abc1de5f2c5bfd67c4dff
closed: 2026-12-29
created: 2026-12-29
entry_kind: bug
log:
- '2026-12-29 open created codescout:11524cc6-514a-433f-9da3-1e332885a596'
- '2026-12-29 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-29
---

**Seen 2026-12-29** in a review of the in-place memory refresh, by a read-only scroll of a live Qdrant store and by reading the code; not reproduced by a write.

**Cause:** the key of a memory is only the project name or the member id (`checkout_keys`), and the point id is a UUIDv5 of project id, bucket and title. All projects of a machine share one Qdrant collection. Two directories with the same id and a topic of the same name therefore share one point.

**Effect:** the last writer wins. `memory(action="read", query=...)` in one project answers with the text of the other. `index --verify` reports the topics of the other project as orphans and advises to delete them, and since 28dc03397 it reports the shared titles as different texts. `migrate-memories --in-place` then replaces them, and a refresh in the other project puts them back.

**Seen live:** one id used by a standalone project and by a member of an unrelated workspace, 8 points, 3 of them with titles that both hold.

**Today:** the hint and the manual say to read the `refreshed` list of `--dry-run` first.

**Fix in work (not merged on 2026-12-29):** the branch `memory-key-isolation`: the owner keeps the name, and a second directory gets `name~<hash of its path>`. Chosen over a refusal, see [[knowledge/adr/2026-12-29-one-name-has-one-owner-directory-memory-points-follow-the]]. Conditions: an independent review before the merge, and no copy of the `preferences` bucket. The code index had the same defect and is fixed: `2026-12-01-the-code-index-is-keyed-on-project-name-alone...`.

## Closed

Fixed in merge `05c8e31ea` (`memory-key-isolation`: commits `0866be2e4`, `707d1dcfe`, `1be6a5327`):

- **Split-key isolation (`src/memory/checkout.rs`, `src/retrieval/index_owner.rs`, `src/agent/mod.rs`):** the first checkout that mutates memory points under a project/member name owns it and keeps the bare name (zero migration for single-owner projects; code-index owner has priority when no memory owner record exists yet). Any second checkout with the same name gets `<name>~<8 hex path hash>` (and its linked worktrees get `<name>~<hash>@<wt>`, tested for both root and workspace members). Owner records live in `<data dir>/codescout/memory-owners` for Qdrant and inside a shared `CODESCOUT_SQLITE_DIR` (none for default per-project SQLite dirs).
- **Safe migration (`src/migrate/memories.rs`, `src/main.rs`, `src/tools/semantic/index.rs`):** `migrate-memories --in-place` in the split project refreshes topics from files and copies pre-split facts once (`copied`), leaves `preferences` uncopied and explicitly named (`preferences_not_copied`), and never deletes another checkout's points. Recall (`name_conflict`) and `index --verify` name the owner and exact migration commands.
- **Verification:** `1,958` lib tests + real binary E2E `tests/memory_name_owners.rs` + `integration` + `rebuild_memory_vectors`, `clippy` default and `--no-default-features`, `cargo check --no-default-features` and `server-stack`, 2 independent Opus reviews, plus live Qdrant container E2E (`server-stack`, standalone `a` + workspace member `b` both named `svc`: `a`'s points byte-identical, `b` isolated under `svc~<hash>`, `--dry-run` wrote nothing, `0 missing / 0 orphans / 0 stale` in both, git worktree wrote `svc~<hash>@feat`).
