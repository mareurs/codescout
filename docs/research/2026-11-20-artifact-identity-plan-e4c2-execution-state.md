---
kind: research
status: draft
title: Plan E4c-2 — execution state
owners:
- marius
---

# Plan E4c-2 — execution state (2026-11-20)

**FINAL LANDING 2026-11-21 at the operator's word ("land it when green"):** `integration/identity-e4-e8-20261117` fast-forwarded `58f3c86b6` to `d4645a3cee7b073e9c9542bb1dead053a5aabeeb`. The full gate is green on that exact commit: FMT, CLIPPY, LEAN (12,356 passed), DEFAULT (12,454 passed) and Python all exit 0; 350 s. The two clippy runs replayed artifacts of an earlier run on the same commit, which had finished both clippy lanes. The chain adds `experiments` at `b63b83109` (the owner fixed the TAXONOMY row there) and `d4645a3ce`, a test-only fix (P20). Not pushed. The worktree, the branch `feat/e4c2-contract-20261120` and the SDD workspace are removed. `experiments` has since moved to `5f48a86d4`; it is not merged. `scripts/release.sh codescout-companion` has not run (needs the operator's word). The first gate run on `d4645a3ce` hung for 12.4 h in the LEAN lane's `rustc` test compile (`futex_wait`, 55 s of CPU); I stopped it, and the cause is unknown. The two paragraphs below describe the first landing and are history.

**First landing 2026-11-20 at the operator's word ("land it"):** `integration/identity-e4-e8-20261117` fast-forwarded `160f2fddb` to `58f3c86b631a6715dba3f79bec9dc0a2de0a6051`, the exact commit the full gate passed on (FMT, CLIPPY, LEAN, DEFAULT, Python all exit 0; 549 s). Not pushed, not on `experiments`. **Was still open at the first landing (done at the final landing):** the branch `feat/e4c2-contract-20261120` (worktree `.worktrees/e4c2-contract-20261120`) is kept at `f4d88440b` (contains `58f3c86b6`, plus `experiments` at `39346472c` and the docs commit `2f65d49b3` that repoints five bug-file citations). Its gate is red on one inherited test: `append_entry::taxonomy_recipes::every_taxonomy_append_entry_recipe_is_one_the_code_accepts`, because `docs/TAXONOMY.md:130` (FR-N) still names `docs/trackers/frictions/index.md`, which `experiments` commit `b8e4528f6` renamed to `frictions.md`. `experiments` has the same stale row. E4c-2 never touched either file. Notice 60 asks the owner to fix the row. Then: merge `experiments` again, gate the exact commit, `git fetch .` it, `scripts/worktree-remove.sh`, `git branch -D` after `merge-base --is-ancestor`. `scripts/release.sh codescout-companion` has not run (needs the operator's word). The text below was written before the landing.

**Landing candidate (before the landing):** `58f3c86b631a6715dba3f79bec9dc0a2de0a6051`. The branch `feat/e4c2-contract-20261120` held the finished work. Base: `c8d7acac7` (merge of `experiments`). Nothing is pushed.

Plan: `docs/superpowers/plans/2026-11-20-artifact-identity-plan-e4c2-contract.md` (uncommitted in the main checkout). Spec: `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. The SDD workspace (ledger `progress.md`, briefs, reports, review diffs) is `.superpowers/sdd/2026-11-20-artifact-identity-plan-e4c2-contract/` inside the worktree. Two bug files cite its task reports, so the workspace stays until the landing decision.

## What E4c-2 does

On the derived path (an opted-in repository), an output object that names a document carries `key` and `rel_path`, never `abs_path`. It carries the 16-hex `id` only when a key cannot address the document: (a) the key is null, (b) another document of the checkout holds the key, (c) the document belongs to another repository than the session's, (d) the check could not run. `DocNames` (`src/librarian/tools/derived_read.rs`) holds the decision. The old path stays unchanged until E8. `event_create` takes keys in `also_mutates` and in a `superseded_by` target. Hints teach keys. The G6 sweep test (`src/librarian/tools/g6_sweep_tests.rs`) guards the whole contract.

## Commit chain (base `c8d7acac7`)

| Step | Commits | Subject |
|---|---|---|
| Task 1 | `81a73fe2a`, `a6e5b9774` | boxes and the readers move before any output drops a field |
| Task 2 | `claude-plugins:5623e22` | goal stop hook names the goal by id when present, else key |
| Task 3 | `387bbb124` | `DocNames`; derived `get`, `find`, `workspace_state_at` |
| Task 4 | `e46c62051` | `graph`, `state_at`, `event_list` and the supersession chain hold references |
| Task 5 | `f45722e8c`, `52246e4a3` | write results name documents by key; `key_holders_in_checkout`; fix round 1 |
| Task 6 | `bc6f36511`, `68853b56d`, `7a2166efb` | event inputs take keys; hint texts; two bug files |
| Task 7 | `c2c2955a2`, `519112f39`, `12c4c2257`, `78c3ebe43` | `state_at` id by rule; routed writes id by rule; sweep, guides, manual; guide wording follows the code |
| Fix wave | `0d6410e9a`, `0c6e184e8`, `89a5fd115`, `71817a9e3`, `fe981102b`, `f51e552ef`, `781470395`, `1f7a875fc` | CLI ack `key`; interim stale-row guard; guide row; manual; sweep non-empty checks; nested-repo bug and warn; bug text fixes; provenance |
| Merge 1 | `bb7aed842` | `experiments` at `b14273045` (conflicts: `create_lifecycle.rs`, `create_lifecycle_tests.rs`, `find.rs`, `graph.rs`) |
| Merge 2 | `58f3c86b6` | `experiments` at `111bb3cbb` (clean) |

Reviews: every task and fix round reviewed by Opus. Whole-branch Opus review: "With fixes" (0 Critical, 3 Important). One fix wave, one scoped re-review (all addressed). Merge resolution reviewed by Opus: sound.

## Rulings made by the controller (each with its cost if wrong)

- **P1** Task 5 reads `legibility_scan/mod.rs` as Task 1 left it. Cost: one extra hunk.
- **P2** The Task 6 brief names the merged lines of `artifact.rs` (`flatten_id` stays). Cost: a re-dispatch.
- **P3, P6** Task 2 stops at the commit in `../claude-plugins`; `release.sh` (bump plus four-profile cache) runs only at the operator's word, before any E4c-2 binary runs. Cost if skipped: the goal Stop hook silently fails open.
- **P4** Task 2 runs before Task 3. Cost: none.
- **P5** `matched_items_summary` moves in Task 1's fix round. Cost: one hunk.
- **P7** Task 4 carries Task 3's minors M1-M4. Cost: about 40 lines.
- **P8, P12, P14** The derived `state_at` top level names its subject by `key`, and by `id` when `DocNames` says so; no `rel_path` (the guide router reads a top-level `rel_path` and would reroute the hint; verified at `adapter.rs`, pinned by E4c1-R4). Cost: a `state_at` caller has no `rel_path`; `id` or `key` still addresses the document.
- **P9** A sub-project create lists the git root (the brief), not the plan's Review Focus 4 wording. Cost: one test expectation.
- **P10** The lifecycle ignore check uses libgit2 in process. Cost: one hunk.
- **P11** The hint wording "Get the key from find" stays although `find` shows no key on a project that is not opted in. Cost: one false sentence for an old-path user.
- **P13** The full gate runs once on the exact candidate, not inside Task 7. Cost: a lean-lane failure one step later. (It was green.)
- **P15** Guide wording follows the code over the brief's exact text. Cost: p50 margin moved from 7 B to 5 B, then to 9 B after the fix wave.
- **P16** The `link` `previous_status` bug is filed; `scope.abs_path` and `scope.git_root` stay allowlisted "owner unknown".
- **P17** The interim guard from bug [[2026-11-20-a-lone-stale-old-catalog-row-resolves-a-key-to-the-stale-id-so-a-write-by-key-reaches-a-dead-row]] landed: a write by key is refused (with the `reindex` text) when the key's one old row has no file at its path or in the session's checkout. Cost: an old-path behavior change for a lone stale row (an error where a silent dead-row write was).
- **P18** The `DocNames::of_row` / `put_key_and_id` refactor waits for E6 preparation. Cost: E6 touches four emitters instead of one.
- **P19** Two old-path false texts (`doc_ref.rs` classify refusal, `link.rs` hint) join P11.
- **P20** `run_cmd` in `tests/cli_doc.rs` strips `CLAUDE_CODE_SESSION_ID` (commit `d4645a3ce`). `experiments` commit `5115cf622` makes `codescout call doc` add a `_guide` key when that variable is set, and the E4c-1 two-door parity test (`f52189046`) failed inside any Claude Code session. I resolved this semantic merge conflict in the test, as `cli_call.rs` already does, and did not change the new door behavior. Cost: if the `_guide` key is meant to be part of the two-door parity, the test now hides a difference between the doors.

A controller slip, owned: my fix-wave brief said a read of a stale row already fails with ENOENT. I had not verified it. The implementer probed it: `get` by the key answers Ok with a `body_error`. The guard therefore covers writes only (`KeyUse`).

## Open for the operator

1. **Companion release.** `scripts/release.sh codescout-companion` (bump, commit, four-profile cache) before any E4c-2 binary runs.
2. **71 documents keep `id`** in output until the cutover renames them (`codescout key-gate` lists them).
3. **Ids that stay until E5-E7:** semantic `find`, `librarian(context)`, `get` links, `id_note`, and the `move`/`delete` results.
4. **R6.** A write by key resolves over the old catalog until E6. It is refused with a `reindex` text for a duplicate key, for no row, and now for a lone row whose file is gone. A lone stale row whose file still exists at the old path still resolves silently (bug [[2026-11-20-a-lone-stale-old-catalog-row-resolves-a-key-to-the-stale-id-so-a-write-by-key-reaches-a-dead-row]], status `mitigated`).
5. **Old-path hint texts** teach a key where `find` shows none (P11, P19).
6. **`scope.abs_path`, `scope.git_root`** in `find` and `workspace_state_at` still show absolute paths. They name the checkout, not a document. No plan owns them. Does the spec's "no path as a document reference" reach them?
7. **The `artifact_id` alias** (`id_as_artifact_id`, `state_at`'s serde alias): no plan names an owner (bug [[2026-11-20-the-artifact-id-side-doors-of-state-at-and-event-list-skip-resolve-doc-refs]]).
8. **Plan text defects** (the plan is an uncommitted main-checkout doc): Review Focus 4 (sub-project create), Review Focus 6 and R6 (stale-row refusal claims true only in some cases). Bug `9cc05c…` cites that untracked plan (t6r3).
9. **Uncommitted docs in the main checkout** (not committed without direction): the E4b-2, E4c-1 and this state doc, the E4c-1 and E4c-2 plans, scout files, bug `396097a09e7ccda1` (lacks `## Fix provenance`), the `artifact-identity-state` memory edit.
10. **Known gaps:** a nested-repository or submodule lifecycle create drops `id` (bug filed on the branch); the `git_ignores` warn has no test; concurrent cold CLI reads fail with `database is locked`; `doc link --json` and `doc augment --json` changed from `"ok"` to an object; the goal hook's `Array.isArray` gate check bug is not yet filed in `../claude-plugins`; the guides still teach `doc(...)` as an MCP tool where `doc_over_mcp = false` (experiments' own [[2026-11-25-a-53-prompts-teach-doc-as-an-mcp-tool-in-a-project-where-doc:A-53]]).

## Deferred minors (for the next plan that touches the area)

Task 3: M5 (bool to count in `find.rs`), M6 (weak `boxes` assertion), M7 (`get_derived` failure does not degrade to `unsure`). Task 4: duplicated mutation comments in `graph.rs`, partial `state_at` old-path pin, edge-end coverage. Task 5: r3-r5, m2-m6. Task 6: t6m3-t6m5. Task 7: t7m5 (duplicated holders computation), t7m6 (thin `name_the_target` id coverage). Merge: `create_lifecycle_tests.rs:666` comment line is 107 characters. Tasks 1-2: duplicated `tracker_of_hit`; `find_prefix` for a root readme; `open_box` abs_dir from `lookup_git_root`; matrix-test header; no key-only `event list` test.

## Landing recipe (at the operator's word)

1. `git merge-base --is-ancestor 58f3c86b6 HEAD` in the worktree; if `experiments` moved again, merge it, re-run the identity tests, gate the new commit.
2. From the main checkout: `git fetch . 58f3c86b631a6715dba3f79bec9dc0a2de0a6051:integration/identity-e4-e8-20261117` (fast-forward only).
3. `scripts/worktree-remove.sh`, then `git branch -D feat/e4c2-contract-20261120` after `git merge-base --is-ancestor` confirms.
4. `scripts/release.sh codescout-companion`.
