---
kind: entry
status: inbox
title: Editing a file of a sibling repository needs approve_write first, and edit_code, edit_file and the grant answer three different ways
tags:
- write-grant
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-26
tool: edit_code / edit_file
---

**What happened:** I edited files of the claude-plugins checkout from a codescout session. The first edit_code call was refused: write denied, outside the project root, call approve_write(path=<dir>) first. After I granted the buddy directory, a later edit_file in the companion directory (a sibling directory) did not refuse; it returned pending_ack @ack_..., with the hint to call edit_file(path="@ack_...") to write it and approve the directory. I granted the directory with approve_write instead and repeated the edit; the pending ack was never used. Each new directory of the same repository asked for its own grant.

**Cost:** two extra calls for the grants and one repeated edit, plus the doubt whether the held edit had been written (the answer carried wrote_to and abs_path of the file, which reads like success).

**Why it matters:** the same refusal has two remedies (approve_write or the ack path) and the response of a held edit looks like one that landed.

**Reproduced 2026-11-26 on HEAD a29fbc78a-era build:** `edit_file` on a probe file in a sibling directory answered `pending_ack`, `reason`, `hint`, plus `wrote_to` (the project root) and `abs_path` (the probe file). `cat` showed the file unchanged.

**Fix landed (one of three asks):** `4cf8b9827` (experiments), patch-id `fd36357bec1ddb11c63ef78b6e8eb8d70ff3efae`. A held write no longer carries `wrote_to` or `abs_path`, and its `reason` starts with `nothing was written:`. Test: `a_held_write_does_not_claim_a_checkout_or_a_path_it_did_not_write` (`src/tools/core/tests.rs`), red before the change with the two fields in the answer; 279 tests of `tools::core`, `outside_project` and `pending` pass after it. Not done: (1) two remedies for one refusal remain (`approve_write` and the ack replay; the worktree block uses `edit_file(ack=...)`, the outside-root hold uses `edit_file(path="@ack_...")`); (2) a grant for a sibling repository root does not cover its subdirectories. Not run live after the change.

**Worth keeping:** one remedy per refusal; a held edit says in its first line that nothing was written; a grant for the repository root of a sibling checkout covers its subdirectories.

## Evidence (auto)

- row 468895 · edit_file · edit_stale_match · 2026-11-26 14:59:23.633 · old_string not found in <path> Nearest content at lines 309-314: f"The reloaded bodies ({len(body_text):,} bytes) are in `{rel}` — they are NO
- row 468880 · edit_code · write_scope_denied · 2026-11-26 14:58:54.017 · write denied: '<path>' is outside the project root. Call approve_write(path="<path>") fir
- row 468704 · read_file · il1_read_overlaps_symbol · 2026-11-26 14:46:59.984 · source range overlaps named symbol(s): 'loaded_skills', 'scan_from_event' — hint: Use symbols(name='loaded_skills', include_body=true) to read the body directly. Pass force=true to read the raw line r
