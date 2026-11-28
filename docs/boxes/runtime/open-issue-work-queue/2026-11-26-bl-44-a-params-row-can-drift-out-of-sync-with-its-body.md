---
kind: entry
status: done-archived
title: 'BL-44: a params row can drift out of sync with its body counterpart with no check on either side of that direction'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-44
**Task:** NEW, surfaced while closing [[2026-11-26-bl-42-data-repair-rows-live-in-a-body-and-in-no-params-row:BL-42]]: no check detects an existing params row whose CONTENT has gone stale relative to its body (distinct from BL-40/BL-42, which are about row absence)
**Status:** done-archived
**Phase:** 3
**Bug:** [[2026-08-18-no-check-detects-a-params-row-stale-relative-to-its-body]]
**Next:** CLOSED — bug [[2026-08-18-no-check-detects-a-params-row-stale-relative-to-its-body]] is `fixed` and archived (no check detects a params row whose content has gone stale relative to its body counterpart). Row said `partial`.
**Status note:** **done-archived** 2026-09-13 — bug is `fixed` + archived

### BL-44 — a params row can drift out of sync with its body counterpart with no check on either side of that direction

**Valid:** conditional — until a drift check compares body and params field-by-field rather than by id

The claim is that a gap exists, so it holds only while the gap does. Partly narrowed since
it was written: `doctor`'s `params_status_drift` now compares the **status** field on both
sides (it fired on `claim-decay:DC-2` on 2026-09-01 and was correct). Every other field is
still set-difference-on-ids only, so the entry stands. Declared 2026-09-01.

**Re-checked 2026-09-18 at the bytes — has NOT fired, and the confirmation is published
rather than left silent because it is a denominator.** `doctor` holds exactly three
params/body scans and no fourth has appeared: `scan_snapshot_drift`,
`scan_params_behind_body`, `scan_params_status_drift`. The last iterates `ledger.statuses`
and tests `status_token_present` over that one field; the middle one's own doc comment
still reads *"Ids only, never statuses"*. Nothing compares any other field, in either
direction. Checked by reading the scans, not this entry's prose.

**Re-checked 2026-10-01 — has NOT fired.** Read, not matched by name: `scan_params_status_drift`
(`src/librarian/tools/doctor.rs:5766`) still compares only `status`, by enum token over the
entry's body region, and skips any ledger whose `params_schema` declares no status enum. The
other two body/params scans are the id-set ones, `scan_snapshot_drift` (`:4735`) and
`scan_params_behind_body` (`:5547`). A check added since that sounds adjacent does not close the
gap: `row_behind_file` compares a whole-file hash against the catalog row
(`check_row_behind_file(id, abs_path, stored_sha)`), not a field against a field.

Surfaced while executing [[2026-11-26-bl-42-data-repair-rows-live-in-a-body-and-in-no-params-row:BL-42]]'s data repair: diffing `windows-platform-support.md`'s body table against `params` field-by-field (not just by id) found 7 rows present on both sides with different content — `WIN-1`, `WIN-4`, `WIN-5`, `WIN-20`, `WIN-27` had a stale pre-archive `ref`; `WIN-28` and `WIN-29` were worse, `params` held an earlier `open` snapshot with a superseded root-cause summary while the body already carried the resolved `fixed` story. This tracker's own `entry_filter={"status":{"eq":"open"}}` convention would have returned two closed issues as open, with the wrong explanation.

`doctor`'s `params_behind_body` ([[2026-11-26-bl-40-every-drift-check-asks-whether-the-body-kept-up-with:BL-40]]) does not cover this: it computes set difference on ids, so a row present on both sides with disagreeing fields passes it silently. `update_entry` already warns one direction (`snapshot_stale`, params-changed/body-didn't) but nothing scans the other direction — a body edit that never touches params leaves no trace.

Repaired the 7 known-bad rows via `update_entry` (safe — every row already existed) and re-verified by diffing all 35 `WIN-N` rows field-by-field: zero mismatches remain. Left open as a design question whether the fix should be a `doctor` check (report-only, matching `params_behind_body`'s shape) or a write-time guard (symmetric to `snapshot_stale`, firing on a body edit instead of a params edit). Status `dropped` here because nothing is queued to execute — see `docs/issues/archive/2026-08-18-no-check-detects-a-params-row-stale-relative-to-its-body.md` (id `640c4fc65a64461c`, `mitigated`) for the full evidence and the two candidate shapes.

One section per BL-N, and its only job is to **define the token**. `link_scan` derives a citable
definition from a `## <ID> — <title>` heading and from nothing else, so until 2026-08-18 this
ledger — which defines the queue everything else cites — could not be cited at all: 117 BL-N
references from 37 other files resolved to nothing, and the table above defined none of them.
Deliberately terse; the table holds status, phase and bug id, and `next` (catalog-side) holds the
working notes.

**When you add a BL-N, add its section here too.** Not optional and not the table — confirm with
`librarian(action="doctor")`, which reports `ledger_defines_nothing` / `entry_without_definition`.
See `docs/issues/archive/2026-08-18-an-index-row-satisfies-the-drift-check-but-defines-no-citable-token.md`.


**Shipped 2026-08-30** — `92228de0`, patch-id `0ba7a71b3f8462e8`. `scan_params_status_drift` ships beside the three id-set scans, on the same `ParamsBackedLedger`. Gate green (4873/0 full, 3385/0 lean — lean is unchanged because `doctor` sits behind the `librarian` default feature and that lane compiles none of it).

**Measured before any Rust was written.** A naive compare gives 26 findings of which **20 are `done, archived` vs `done-archived`**; absorbing that one rendering difference takes it from 77% noise to 6 findings on 101 rows. Sensitivity **91.4%** over 536 simulated drifts (490 flagged / 46 silent) — stated in the violation message rather than implied. Coverage is **4 of 9** ledgers, not the 6 first estimated: I had measured the schema and *assumed* the rendering, and two ledgers use a heading plus `**Status:**` rather than a table row, so a single-locator version would have skipped **30 of 131** exposed entries silently. Boundary-anchored regex rather than stripped punctuation, because stripping makes `done` a substring of `abandoned`. Two mutations with disjoint kills; the first exposed a test of mine that died on its first assertion without ever reaching the guard its name claimed (→ `reconnaissance-patterns:R-130`).

**The drop-and-reopen is the part worth keeping.** This was dropped as *"a design decision, not a queued task"* once the 7 `windows-platform-support.md` rows were repaired, then re-opened when the predicted failure fired. The class then recurred inside this very queue: [[2026-11-26-bl-49-workspace-post-compact-flushes-lsp-without-prewarming:BL-49]] / [[2026-11-26-bl-56-sdd-ledger-directory-and-its-catalog-rows-both:BL-56]] / [[2026-11-26-bl-60-the-cli-s-artifact-create-artifact-update-silently:BL-60]] / [[2026-11-26-bl-64-reindex-cli-carries-a-broken-copy-of-a-deliberately:BL-64]] held params rows disagreeing with this committed body, **params always the older side** — [[2026-11-26-bl-60-the-cli-s-artifact-create-artifact-update-silently:BL-60]] read `open` / "not yet scouted" for a fix that was shipped, archived and live-verified, and carried the dead pre-archive bug id. The drop-time prediction in [[2026-11-26-bl-42-data-repair-rows-live-in-a-body-and-in-no-params-row:BL-42]]'s detail named that consequence verbatim, and a resuming session hit it without knowing the prediction existed. Two of two mirrored trackers ever swept, and self-inflicted by the documented workflow: `body_edits` moves the body with no surface reporting params left behind, because `snapshot_stale` and `params_behind_body` are both id-set checks and every id matched.

Rows repaired; **the gap itself is untouched**, which is why this entry is `partial` rather than `done` and why its `**Valid:**` condition above still holds.

*(Moved out of the queue table 2026-09-13 when the Status column became a projection of `params`. Its params `status` was `dropped` — the middle state, never advanced when the entry was re-opened and shipped; set to `partial` here, which is this queue's value for "the work landed, the claim stands". That mis-state is a fourth instance of this entry's own class, in this entry's own row.)*
