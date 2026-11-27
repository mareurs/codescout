
# Worktree merge → catalog reconciliation

> **UPDATE 2026-07-17 — a first-class overlay flow is built on `experiments`
> (not yet on `master`).** The post-hoc reconciliation below is what's true on
> `master` today and remains the LEGACY fallback for UNREGISTERED worktree rows.
> On `experiments`, a worktree-overlay feature makes reconciliation write-time
> instead of merge-time: worktree sessions read the main catalog via an overlay
> and fork-on-first-write into shadow rows (recorded `worktree_of` link +
> `worktree_fork` base-snapshot event + durable `worktree_registration` row that
> survives `git worktree remove`); merge is `librarian(action="merge_worktree",
> root=…, [dry_run]/[abandon])` — it folds ONLY the shadow's DELTA onto main
> (never bare-grafts a seeded shadow), three-ways scalars (main wins on
> conflict), renumbers colliding entry ids, and closes the registration. `doctor`
> now flags registered rows as `pending_merge` (skipped by `reseat_worktree`) and
> `prune_missing` refuses a root with an active registration. When this ships to
> `master`, the overlay flow becomes primary and the steps below apply only to
> pre-feature (unregistered) rows. Branch commits: 4450f20f..c2104e90. Design:
> `docs/superpowers/specs/2026-07-17-worktree-overlay-design.md`; plan:
> `docs/superpowers/plans/2026-07-17-worktree-overlay.md`; session log:
> `docs/trackers/archive/worktree-overlay-session-log.md` (F-1..F-4, W-1).

When merging a git worktree branch that created/updated **librarian trackers**, the
catalog needs explicit reconciliation — `git merge` moves file *content* but is blind
to the catalog (`artifact id = sha256(abs_path)`; `append_entry` writes only
`artifact_augmentation.params` in the DB, never the `.md`). Rows created at the
worktree path orphan on merge.

**Do this (once the MCP binary has the tools — `cargo rb` + `/mcp` if `doctor`'s
schema lacks `worktree_scoped_row` / the `fix` enum lacks `reseat_worktree`):**
1. Merge the branch (rebase-before-merge keeps the deterministic renumber path valid).
2. `librarian(action="doctor")` → find `worktree_scoped_row` violations; read each
   `classification` (`no_collision` | `collision`).
3. **no_collision** → `librarian(action="doctor", fix="reseat_worktree", confirm=true)`
   (seeds the main-path id + grafts children across — durable, survives reindex; without
   `confirm=true` it is a dry run). `scoped_out` in the answer is a count per project root,
   not a list of rows: a non-empty one counts rows outside the scope that were not reseated.
   It skips the rows of a registered root; for that root run
   `librarian(action="merge_worktree", root=<worktree root>)` (`dry_run=true` previews). That
   call folds each lineage shadow twin that has a fork event and both rows into its main row
   (`doctor` lists such a row as `collision`), reseats a lineage-less row that has no main twin, and closes the registration
   as `merged` unless a row holds it open. Read its `conflicts`: `missing_fork_event` and `missing_artifact_row` (a lineage twin it
   skipped and left untouched), `reseat_collision` (a
   lineage-less row with a main twin), `reseat_target_missing` and
   `entry_renumber_needs_markdown` (this one keeps the registration `active`) are rows it left.
4. **rows left** (`collision` from `reseat_worktree`, or the `conflicts` above) → no tool folds
   them. Both exits delete EVERY catalog row under the worktree root, not only these, with
   their events, augmentation, links and chunks, so step 3 comes first. After a merge that
   closed the registration, and for a root with no registration: copy by hand what must
   survive, verify (step 5), `git worktree remove`, then `librarian(action="doctor",
   fix="prune_missing", root=<removed worktree root>, confirm=true)` (the root must be gone
   from disk and no active registration may cover it; it also deletes the root's `commits`
   rows). While the registration is `active` (a merge held it open, or you discard the whole
   worktree instead of merging): copy by hand what must survive (an entry held only in params is
   lost for good; an entry in the markdown stays in its file), then `merge_worktree` with
   `abandon=true` deletes the rows and sets
   the registration to `abandoned`, after which `merge_worktree` refuses the root.
   Settle file content via R-3; rewrite live-tree citations + breadcrumb.
5. Verify (`doctor` clean except the rows you chose to leave, entries+events under the
   surviving id), THEN `git worktree remove`; the `prune_missing` exit of step 4 follows the
   removal.

**Ordering is load-bearing: reconcile BEFORE `git worktree remove`** (the `prune_missing` of
step 4 is the one step that follows it). Detection uses `is_linked_worktree` (reads the
worktree `.git` pointer); once removed, the row is unrecognizable and becomes a missing-file orphan that `prune_missing` deletes.
(NOTE: the overlay flow above removes this hazard — its `worktree_registration` row
survives removal, so `merge_worktree` works from DB state alone.)

**Do NOT improvise `reindex` + manual re-augment + `prune_missing`.** A RED-baseline
agent that couldn't discover `reseat` did exactly this — it silently DROPS the
event log (reindex makes a fresh row with no events; prune deletes the old) and relies
on hand-copying params. `reseat` re-points events/observations/links/event_edges
+ migrates augmentation atomically; the improvised path does not.

Tools shipped on `experiments` (commits 49214372..bc1119c9 + 89fd089b); a companion
orchestration skill was investigated and REFUTED by baseline (tools + schema
discoverability suffice). Design: `docs/superpowers/specs/2026-07-10-worktree-merge-tracker-safety-design.md`.

## Cross-machine (two clones, not a worktree) — schema and params are mutually gating

Measured 2026-08-31 reconciling this desktop's catalog against the laptop's. The
worktree flow above does not cover it: a worktree has a `worktree_fork` creation
event to three-way against, and a second clone has none.

**The trap.** When two hosts have both migrated an augmentation's `params_schema`
AND its `params` to a new field shape, you cannot restore one field-group at a time
in either order. `codescout call doc '{"action":"augment",…}'` validates merged params against the schema, so:

- old stored schema **rejects** new params, and
- new schema **rejects** the old stored params.

Measured on `research/README` (`5086e3c7c0b9d83c`): stored schema had
`required: [file, …]` **plus `additionalProperties: false`**, while the incoming rows
carried `path` — so they failed on **two** counts at once (missing `file`, unexpected
`path`). Sanity checks confirmed old/old and new/new both accept, so the
incompatibility is exactly the swapped field. `fable-tuning-findings`
(`a54abaec32f18717`) showed the same mutual rejection on `claim` vs `title`.

**The escape is one atomic call, and it is a designed affordance rather than a
bypass.** `validate_merged_against_schema` (`src/librarian/tools/augment.rs:36-52`,
called at `:424`, comment-tagged `F-5`) validates merged params against *the schema
this call supplies*. So a single `codescout call doc '{"action":"augment","merge":true,…}'` carrying params and
`params_schema` together is fully validated against the target schema — not slipped
past a guard. The three-call alternative (permissive schema → params → real schema)
writes shape fields twice for no gain — and did, until 2026-08-31, additionally risk the
write-through clobber described below. Still current — verified against
`src/librarian/tools/augment.rs`: `validate_merged_against_schema` still at lines 36-52,
comment-tagged `F-5` at its call site.

**Two hazards that bite here specifically.**

- **`codescout call doc '{"action":"augment",…}'` used to republish the WHOLE augmentation row**, so a call changing
  one field published its stale siblings over a correct sidecar. **Fixed 2026-08-31 at
  `eab7fca3`** — the write-through now refuses to republish a field the calling merge never
  authored; archived at
  `docs/issues/archive/2026-08-31-artifact-augment-write-through-republishes-the-whole-row.md`.
  The fix's own framing is the part worth keeping: this mechanism sits directly in front of
  `sidecar_shape_drift`, whose design position is that when row and committed file disagree
  **the direction is undecidable without a human** — and the write-through was silently
  deciding it. Prefer atomic calls anyway, for the schema reason above rather than this one.
  Still current — `augment.rs` still carries `sidecar_write_through`, its doc comment naming
  exactly this refuse-to-republish behaviour, plus the regression test
  `a_merge_call_refuses_to_republish_a_shape_field_it_did_not_set`.
- **`append_entry`'s high-water mark collides across hosts.** It already refuses id
  allocation from a *worktree* (`src/librarian/tools/append_entry.rs`, `is_main_checkout_artifact`
  guard) on exactly these grounds, but that check alone cannot see a second clone. Measured:
  desktop `entry_high_water_R: 146`, laptop `147` unpushed, and both desktop allocator
  inputs resolved to 147. **Status `mitigated`, not fixed** (tags
  `cluster/shared-resource-carries-no-owner`). A 2026-09-02 mitigation made `append_entry`
  refuse when the target ledger had unpushed commits on its own branch; **that refusal was
  REMOVED 2026-09-11** (its only remedy, "push this ledger's commits", is an action no session
  may perform unasked, and it never prevented the collision — it only converted an invisible
  divergence into a pushed one). `append_entry` now ALLOCATES OPTIMISTICALLY — pinned by
  `allocation_succeeds_while_the_ledger_has_unpushed_commits` (`append_entry.rs` tests). The
  collision is now caught at `pre-push`, on the merge commit that resolves a rejected push (the
  ENTRY-ID COLLISION SCAN in `scripts/pre-push-foreign-session-guard.sh`), not at allocate time.
  Fix record: `docs/issues/archive/2026-09-10-append-entry-refuses-on-unpushed-commits-with-a-remedy-no-session-may-perform.md`.
  **Gaps named in the original bug file's own `unverified` field** (written while the allocate-time
  refusal still existed; only (1)'s wording changes now): (1) a peer who allocates and pushes
  while this host has not fetched collides undetected until the push-time scan, since
  `@{upstream}` is stale until fetched and an unpushed peer commit is unreachable by any local
  check; (2) it covers prose ledgers only — a params ledger's committed index-table
  rows (`body_claimed_indices`, `catalog/augmentation.rs`) collide the same way with no
  guard in front of the params allocation path; (3) the sibling detector
  (`entry_defined_twice`, `scan_entry_defined_twice` in `tools/doctor.rs`) has a 0-for-0
  real-world track record — validated only against fixtures, never yet caught a genuine
  collision. Bug file (archived, not deleted):
  `docs/issues/archive/2026-08-31-append-entry-high-water-mark-collides-across-hosts.md`.
  It moved to `archive/` on `status: mitigated`, and `mitigated` is not `fixed` — treat the
  gaps above as still open work, not documentation debt.

**Establish sync direction empirically, never by heuristic.** "Longer field = newer"
was wrong on 5 of 9 `render_template`s — the other host had *condensed* them. What
settled it was byte-comparing one host's catalog against the committed sidecars.

**Prefer a field-level union to a wholesale copy.** Two hosts' row counts matching
(30 vs 32) says nothing about per-field content: 10 rows carried a `verdict` on one
host and `<none>` on the other, so copying either side's params would have erased ten
fields while every count looked healthy.

**`length()` on TEXT is CHARACTERS, not bytes** — `length(CAST(x AS BLOB))` is bytes.
Six wrong "N bytes" claims in one session came from this.

Full design and the rejected alternatives:
`docs/superpowers/specs/2026-08-31-cross-machine-catalog-integration-design.md`
(§ 1.3a is this deadlock — still current, verified against the live file: same
`validate_merged_against_schema` citation, same schema/params mutual-rejection table,
plus a follow-up note there that the write-through fix narrows but doesn't remove the
argument for atomic calls). Recovery plan and its 47 steps:
`docs/superpowers/plans/2026-08-31-cross-machine-catalog-recovery.md`.

**A catalog-only task leaves no git anchor unless its event carries one.** When a task's
entire output is catalog-side — params restored, shape migrated, nothing written to a file —
there is no commit, so `codescout call doc '{"action":"event_create",…}'`'s `anchor_commit` / `head_commit` are the only thing
that can place the work in repo history. Measured 2026-08-31: two events recording a
cross-host schema migration were written with both fields empty, leaving a wall-clock
timestamp as the sole locator. Pass `head_commit` explicitly on any event whose task will not
produce a commit.

## After `merge_worktree` the files still carry the worktree's ids (measured 2026-10-09)

`merge_worktree` reseats and folds the CATALOG rows. It does not rewrite files. A bug file or ADR that
was written from the worktree keeps a frontmatter `id:` hashed from the worktree path, and `doctor`
then reports `frontmatter_id_mismatch` for it. Measured: one ADR and four new bug files. After the
merge, run `librarian(action="doctor", fix="repair_frontmatter_id")` as a dry run first. It lists every
mismatch under the root, so check that the list holds only your files. Then apply with `confirm=true`
and commit the one-line `id:` changes. A catalog row can also stay behind its file
(`row_behind_file`): `librarian(action="reindex")` reconciles it.

## `merge_worktree` and the read door

The root-membership query that selects a worktree's rows is an EXACT comparison
(`path_at_or_under_sql` / `root_and_prefix`, `src/librarian/util.rs`), not `LIKE`, so
`.worktrees/feat_1` no longer selects the rows of `.worktrees/FEAT_1` (see `catalog-sql-hazards`).
In `merge_one`, a MAIN row the read door cleared (`read_door::cleared_by_the_read_door`; its file
resolves outside the repository) skips the frontmatter three-way (step 6): the field list is empty,
so neither the fork's recorded `base_frontmatter` nor the shadow's copy is printed in `conflicts`,
written into the `worktree_merge` event, or applied to the main row. The `worktree_fork` event itself
is immutable and keeps the base.

## `git checkout <rev> -- <path>` is not a staging command to the stage recorder

The recorder claims a `(blob, path)` pair for the session only on `git add`, `git rm --cached` or
`git commit`. `git checkout <rev> -- <path>` stages the file but stamps it `-` (unattributed), and
re-adding the same bytes does not repair it. If a peer is also dirty on that path in the main
checkout, the pathspec guard and `scripts/commit-mine.sh` then refuse the commit. To drop one file's
change from a branch, make that commit with plumbing: verify `git diff-tree -r --name-status HEAD
$(git write-tree)` lists only that file and the blob equals the target rev's, then `git commit-tree`
and `git update-ref <branch> <new> <old>`. Do not use `CODESCOUT_INDEX_ACK`: its trailer names the
peer as co-author of text that is yours.

