
# Artifact identity redesign — where the work stands (checked 2026-11-27)

Spec v5 (`docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`): committed files are the only store, the catalog is a derived index, the key is the lowercase filename stem, one closed citation grammar. The series ends on the derived index alone, with no backward compatibility (ADR `docs/boxes/knowledge/adr/2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md`; D11 and D12 in `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md`).

## Where each plan is

Landed on `experiments` (each plan's rulings, measurements and deferred findings are in its state doc `docs/research/<date>-artifact-identity-plan-<id>-execution-state.md` or its plan file, not here): A, B1, B2, C1, C2, C3, the atomic write door, D (`cutover`), E1, E2, E3 (a key or `[[key]]` for `id`), E4a, E4b-1, E4b-2, E4c-1, E4c-2, E4d, E5a, E5c, E6a, E6b, E7a, E7b-1, E7b-3, E7c-1, E7c-2, E7d. Plans for E7b-2, E7b-3, E7c-1, E7c-2 and E7d are in `docs/superpowers/plans/`.

Not started: E7e (reads without hex ids; `context`, `status`, `doctor` on the derived index) and E8 (migration run on about 70 repositories, then delete `catalog/`, the old store, the indexer and the audit tables). The design for E7b is `docs/superpowers/specs/2026-11-25-typed-state-file-homes-design.md`.

**STATE 2026-11-27 evening.** E7d is on `experiments` at `9a54dd919` (fast-forward; branch commits `2ffd661e5`..`fdf328c47`, plan `docs/superpowers/plans/2026-11-27-artifact-identity-plan-e7d-the-worktree-overlay-goes.md`). The action `merge_worktree`, `doctor fix=reseat_worktree` and the checks `worktree_scoped_row` and `active_worktree_registration_root_missing` are gone; `ensure_old_row` has two cases (no fork, no registration); `catalog/graft.rs` is `#[cfg(test)]`. The read side of the overlay stays for E7e and now needs no registration: `overlay_exclusions` unions the active registrations with the worktrees git lists for the main checkout, and `session_shadow_pairs` pairs a worktree row with its main row by relative path as well as by link (recon entry `2026-11-27-artifact-identity-e7d-r3-dropped-the-registration-the`). `doctor fix=prune_missing confirm=true` now prunes dead registered roots (the registration rows survive). Gate green on `fdf328c47`; it does not cover the heavy python suites, `server-stack` and `local-embed` weight tests (CI). The worktree `.worktrees/e7b2-params-refusal-20261125` and its branch stay for E7e. Carried to E7e: other umbrella members' worktree rows are not excluded by the git listing and `scope=all` applies no exclusion; `get` `overlay_hint` reads link pairs only (use `session_shadow_pairs`); `seed_shadow`, `seed_fork_event`, `seed_main_tracker`, `wt_ctx` and `read_door_tests.rs:2064`. Carried to E8: the `worktree_registration` table and its audit entries, the `worktree_fork`/`worktree_merge` CHECK, `catalog/graft.rs` with `pre_fix_move`, `ensure_old_row`, `refresh_old_row_if_present`, `old_rows_maintained`, `worktree_twin_id`, `main_path_for`, and the E7c-2 items. Text left: `CHANGELOG.md` [Unreleased] still advertises `merge_worktree`, `reseat_worktree` and `graft` (release duty); three stale `fork-on-first-write` comments (`doctor.rs:10655`, `refresh.rs:593`, `catalog/mod.rs:565`); the `fix` schema opens with "scoped to root= or the active project"; remedy step 3 cannot promise "before the next reindex" after a prune. Open at the operator's word: delete the backup branch `e7c1-before-rebase`; move this series' state into a `stream` entry in `runtime/work-streams`; the design question that `move` rewrites `[[old-key]]` citations while `rekey_prefix` refuses (R3 of E7c-2).

## Decisions that still bind (operator)

- Every project must have git; a project without git gets a suggestion to run `git init` (E8 duty, no non-git fallback for the derived index).
- A read may write `.codescout/derived.db` (also in read-only projects).
- Soft targets for `state_at` timing: `measure_reader_timings` prints `SOFT MISS` and does not fail. The fix when it matters is to store the first-parent line in the derived index.
- E6 flips only in opted-in checkouts (`/.codescout/derived.db*` in the root `.gitignore`). Rollback switch `CODESCOUT_DERIVED_WRITES=0`.
- A linked worktree write resolves in the session's own checkout: no shadow row, no `worktree_fork` event, no `worktree_of` link.
- Output rule on the derived path: an object naming a document carries `key` + `rel_path`, never `abs_path`, and `id` only where `DocNames::needs_id` says a key cannot address it.
- Frozen files stay frozen until the operator repairs the code that names them. `trackers apply` is the point of no return, not `build`. Run `cutover` first, then `trackers apply`.

## Rules that bite when resuming

- A full gate runs only on an UNTOUCHED tree (no implementer holds an open round); see session-log F-16.
- `TOOL_SURFACE_CHAR_BUDGET` is 57_574 (`server.rs`, `tool_surface_under_budget`). Re-measure after any advertised description or schema edit; a budget move needs the log entry the test's red names. The `librarian` description has its own 1,800 cap.
- SDD ledgers are git-ignored inside the worktree and die with it. Copy the rulings into the plan or state doc before `scripts/worktree-remove.sh`.
- Never merge into `experiments` or push without the user's answer. Landing route: merge `experiments` into the branch in a worktree, gate that exact commit (`CODESCOUT_GATE_TMPFS_BASE=/dev/shm ./scripts/gate.sh`, with a `timeout_secs`), check peers' staged files, `git merge --ff-only` in the shared checkout, `scripts/worktree-remove.sh`, `git branch -d`.
- Filtered test runs by an implementer miss repo-wide guard tests (for example `every_embed_call_outside_the_seam...`); only the full gate runs them. Never `git add -f` a git-ignored scratch report.
- Push state on 2026-11-27: `origin/experiments` is `034e4783f` (2026-11-10); `origin/experiments-albert` is `691fbe723`. Local `experiments` is far ahead, from many sessions, and the pre-push guard needs an operator ack that names the other sessions.
- Session log id `abff63149e3c24e8`; B1/B2 rulings docs `8721253ab393c824`, `4c82d96fc9952e98`.
