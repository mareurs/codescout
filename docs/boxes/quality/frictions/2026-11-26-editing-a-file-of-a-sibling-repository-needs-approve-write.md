---
kind: entry
status: fixed-verified
title: Editing a file of a sibling repository needs approve_write first, and edit_code, edit_file and the grant answer three different ways
tags:
- write-grant
closed: 2026-12-20
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-12-20 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-12-20
tool: edit_code / edit_file
---

**What happened:** I edited files of the claude-plugins checkout from a codescout session. The first edit_code call was refused: write denied, outside the project root, call approve_write(path=<dir>) first. After I granted the buddy directory, a later edit_file in the companion directory (a sibling directory) did not refuse; it returned pending_ack @ack_..., with the hint to call edit_file(path="@ack_...") to write it and approve the directory. I granted the directory with approve_write instead and repeated the edit; the pending ack was never used. Each new directory of the same repository asked for its own grant.

**Cost:** two extra calls for the grants and one repeated edit, plus the doubt whether the held edit had been written (the answer carried wrote_to and abs_path of the file, which reads like success).

**Why it matters:** the same refusal has two remedies (approve_write or the ack path) and the response of a held edit looks like one that landed.

**Reproduced 2026-11-26 on HEAD a29fbc78a-era build:** `edit_file` on a probe file in a sibling directory answered `pending_ack`, `reason`, `hint`, plus `wrote_to` (the project root) and `abs_path` (the probe file). `cat` showed the file unchanged.

**Fix landed (one of three asks):** `4cf8b9827` (experiments), patch-id `fd36357bec1ddb11c63ef78b6e8eb8d70ff3efae`. A held write no longer carries `wrote_to` or `abs_path`, and its `reason` starts with `nothing was written:`. Test: `a_held_write_does_not_claim_a_checkout_or_a_path_it_did_not_write` (`src/tools/core/tests.rs`), red before the change with the two fields in the answer; 279 tests of `tools::core`, `outside_project` and `pending` pass after it. Not done: (1) two remedies for one refusal remain (`approve_write` and the ack replay; the worktree block uses `edit_file(ack=...)`, the outside-root hold uses `edit_file(path="@ack_...")`); (2) a grant for a sibling repository root does not cover its subdirectories. Not run live after the change.

**Second fix landed:** `5223519e0` (experiments), patch-id `1e9b1ef46da5048aa3d205ece665ccd61f4e29f1`. Reproduced 2026-11-26: after the hold, `edit_file(path="@ack_…")` was refused by the worktree guard ("git worktrees detected but workspace(action='activate') has not been called") although the target lay outside every project, and the answer minted a second handle on the `ack=` grammar: three calls for one write. Cause: `guard_worktree_write_for_target` ran before `maybe_replay_ack` and judged the handle string (`src/tools/edit_file/mod.rs:558`, `src/tools/create_file.rs:102`). It now reads the pending write the handle names (`src/tools/core/guards.rs`). Test `the_worktree_guard_judges_the_target_of_an_ack_handle_not_its_spelling`, red before with the refusal above; 921 tests of `tools::core`, `edit_file`, `create_file`, `approve_write`, `overwrite_ack` and `worktree` pass after. Also found: `ack=` on an out-of-scope handle already answers with a clear redirect to `path="@ack_…"`, so the two grammars are intended, with different grants. Not run live: the server binary of this session predates the fix.

**Worth keeping:** one remedy per refusal; a held edit says in its first line that nothing was written; a grant for the repository root of a sibling checkout covers its subdirectories.

## Evidence (auto)

- row 468895 · edit_file · edit_stale_match · 2026-11-26 14:59:23.633 · old_string not found in <path> Nearest content at lines 309-314: f"The reloaded bodies ({len(body_text):,} bytes) are in `{rel}` — they are NO
- row 468880 · edit_code · write_scope_denied · 2026-11-26 14:58:54.017 · write denied: '<path>' is outside the project root. Call approve_write(path="<path>") fir
- row 468704 · read_file · il1_read_overlaps_symbol · 2026-11-26 14:46:59.984 · source range overlaps named symbol(s): 'loaded_skills', 'scan_from_event' — hint: Use symbols(name='loaded_skills', include_body=true) to read the body directly. Pass force=true to read the raw line r

## Now

Re-measured 2026-12-18, part fixed. Fixed: a held write now says "nothing was written: '<path>' is outside the project root" with no wrote_to or abs_path (4cf8b9827, src/tools/core/write_ack.rs:144); approve_write is retired (a4fb31280), so one remedy is left. Both are in experiments and in installed bb40a5ffc; usage.db: 3 misleading answers before, 0 after (17 of 18 @ack_ replays succeeded). Still open, ask (2): the grant is the file's parent directory (write_ack.rs:124-127), and no grant covers the root of a sibling repository, so each new directory of the same sibling repository asks for its own handle and grant.

## Closed

Verified fixed at HEAD c1592d562, 2026-12-20, by a read-only check and a re-read of the code. A held write now answers 'nothing was written: <path> is outside the project root' and carries no wrote_to or abs_path (src/tools/core/write_ack.rs:140-146; test a_held_write_does_not_claim_a_checkout_or_a_path_it_did_not_write, src/tools/core/tests.rs, in 4cf8b9827). approve_write is retired (src/server.rs:7981, replaced by the @ack handle), so there is one remedy; the worktree guard that 5223519e0 patched was removed by 99c43a10b. Residual, named in the entry as not done: the grant is the file's parent directory, so each new directory of a sibling repository asks for its own handle.
