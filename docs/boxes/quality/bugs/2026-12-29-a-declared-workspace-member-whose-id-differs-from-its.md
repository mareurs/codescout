---
kind: entry
status: fixed
title: A declared workspace member whose id differs from its project.toml name gets two memory keys
closed: 2026-12-30
created: 2026-12-29
entry_kind: bug
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> landed codescout:01f58610-aac5-477d-b2ef-36a7ca1a0366'
- '2026-12-30 landed -> fixed codescout:01f58610-aac5-477d-b2ef-36a7ca1a0366'
severity: med
status_since: 2026-12-30
---

When `workspace.toml` declares a member with an `id` that differs from the member's `project.toml` `name`, two different memory keys are used for the same directory:
- An MCP server started directly in the member's directory keys memory points by `project.toml` `name`.
- The enclosing workspace's server, `codescout index`, `codescout migrate-memories`, and CLI/dashboard contexts key memory points by the declared workspace `id`.

Consequences (pinned as `KNOWN GAP` tests in `src/tools/memory/tests.rs::declared_member_whose_id_is_not_its_name`, commit `0ef6345e6`):
1. A CLI or dashboard `memory(action="delete")` answers `"ok"` while leaving behind the point written by a server in the member's directory.
2. For a member with its own `.git`, the workspace's server and the member's server write two points for one topic file, so a search through the workspace's server can return stale text.

**Design question:** Decide which key is authoritative for a declared member whose `id != name`, aligned with [[2026-12-29-first-checkout-keeps-the-bare-memory-name-a-second-directory]], then unify server and CLI key resolution and flip the pinned `KNOWN GAP` tests.

## Now

**Decided by the operator (2026-12-29, relayed from session 01f58610):** a directory opened as a root keeps the name of its own `project.toml`. Where `codescout` knows that the workspace `id` differs, it names the fix: `name = "<id>"` under `[project]` in the member's `.codescout/project.toml`, then `codescout migrate-memories --in-place` and `codescout index`. Rejected: using the declared `id` everywhere (onboarding writes each discovered project into `workspace.toml`, so a parent could change a child repo's key; an unreadable `workspace.toml` reads as absent; `worktree_ids` and `semantic_search.rs` read the name from disk; `uncopied_facts` copies only after a name split).

**Next (new branch, after `migrate-memories-parent-walk` is merged):**
1. Keep the on-disk name next to `member_id` (`tool_ctx_for`, `load_member_active_project`), refreshed on config reload.
2. Print the note in `index --verify` and `migrate-memories`, including guidance on old points left under the previous name (they remain and no path reads them again).
3. A `memory(action="delete")` by `id` warns when a point of the topic remains under the on-disk name.
4. Update `src/tools/memory/tests.rs::declared_member_whose_id_is_not_its_name` (commit `0ef6345e6`): delete test expects the warning with points `(1, 0)`; two-servers test keeps `(1, 1)` citing the decision; add the `name = "<id>"` unification test (verified in a temporary test on `0ef6345e6`: `(NAME, ID)` transitions `(1, 0) -> (1, 1) -> (1, 0)` after delete, search returns latest text).
5. File the decision in `knowledge/adr` alongside the code.

**Limits:** user acts once per member; a member without `project.toml` needs the file created; two parents declaring one directory under two ids remain unsolved.

## Fix provenance

- **SHA:** `9cb990f63e12363a9e4dd0e6bdc92896134095a1` (`declared-member-one-name`)
- **patch-id:** `4faf191a7ae75b0f753b462423358eb723dae064`
- **SHA:** `daed1bb4997e036fd09216ee6c78a9c7ebcea376` (`declared-member-one-name`)
- **patch-id:** `b64bf867391f0acb10ad383bedd99234cc91e72d`
- **SHA:** `daea768af733615a851df5ed722f5124199d9c18` (`declared-member-one-name`)
- **patch-id:** `abeb525190d97d1694ba2bde034c5dae1298a293`

## Closed

Fixed as decided, in [[2026-12-30-a-workspace-member-keeps-the-name-in-its-own-project-toml]]: both names stay valid, and codescout says so. `codescout index --verify` and `migrate-memories` answer with `two_names` (the line to set, its file, what stays behind). A memory delete by id looks where a server in the member's directory files the topic, its own sqlite-vec store included, and warns with the call that removes the point.

Step 1 changed: no name is kept beside `member_id`; `TwoNames::of` reads it when asked.

Verified: 763 lib tests (`tools::memory`, `tools::semantic`, `workspace`, `agent`) and the 4 tests of `tests/memory_name_owners.rs` with the real binary, in a clean environment; clippy on default, `--no-default-features` and `dashboard,server-stack`; an Opus review, approved. Not run: the full suite, `gate.sh`, a live Qdrant, `migrate-memories` without `--dry-run`.

Limits: until the user makes the edit, a search through the workspace's server can still return the older text. A delete by a server in the member's directory does not look under the id. A member inside a linked worktree got no note in the first fix; since a change of the same day it gets the note and the warning, and only the root of a linked worktree whose main checkout codescout finds, which has one key, gets none. In a linked worktree without a `workspace.toml` of its own, `index --verify` and `migrate-memories` do not find the workspace and give no note.
