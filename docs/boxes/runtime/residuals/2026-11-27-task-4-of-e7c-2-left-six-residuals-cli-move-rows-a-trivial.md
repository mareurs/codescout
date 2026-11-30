---
kind: entry
status: done
title: 'Task 4 of E7c-2 left six residuals: CLI move rows, a trivial door row, a dead refile, the rekey_prefix guard, a provenance list'
closed: 2026-11-30
created: 2026-11-27
entry_kind: residual
log:
- '2026-11-27 open created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-11-30 open -> done codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-30
---

Residuals of E7c-2 Task 4 (branch `feat/e7b2-params-refusal-20261125`), none blocking. Each was read at the lines named.

1. `tests/cli_doc.rs` `a_shared_key_is_refused_by_the_cli_naming_both_holders` (~959) and `a_key_nobody_holds_is_refused_by_the_cli_naming_the_scope` (~996) lost their `move` rows: `move` resolves its key over the derived index in the verb, not in the door, so those tests (they list the old-catalog door's verbs) cannot hold them. A CLI `move` leg for a shared and an unknown key, over an opted-in checkout, is not pinned at the CLI.
2. `src/librarian/tools/doc_ref.rs` `a_key_in_a_field_the_action_does_not_read_is_left_alone` (~925): its `move` row (a stray `dst_id` and `src_id`) proves nothing now, since `move` is in `DERIVED_WRITE_ACTIONS` and the door never resolves a writer's key. Drop the row, or replace it with a door-resolved action that does not read the stray field.
3. `ArtifactStore::refile` (`src/librarian/artifact_store.rs:263`, backends at 487 and 653) has no production caller since `doc(move)` stopped refiling vectors (R5): its callers are the three tests of `backend_tests` and the test stores of `indexer.rs`, `reindex.rs` and `doctor.rs`. Delete it with the old catalog (E8). The comments around it were reworded in Task 4; the method was not deleted, because clippy does not flag a trait method.
4. `src/librarian/adapter.rs` `doc_call_can_write`: `rekey_prefix` keeps the worktree guard for a dry run, as a comment-only change of Task 4 says. Its preview now writes nothing, so it could narrow to `force` like `delete`; the two tests that pin the whole guard (`doc_calls_that_can_write_are_still_refused_in_an_unactivated_worktree_repo`, `doc_call_can_write_is_keyed_on_the_effect_not_the_action_name`) would change with it.
5. `bundled/write_targets.py:42` `ARTIFACT_WRITE_ACTIONS` lists `graft` (a transcript scan reads past calls, so it stays) and omits `rekey_prefix`, a call that rewrites a file now. Whether the omission loses a target of `file-provenance.py` is not checked.
6. Carried from the E7c-1 minors entry `2026-11-26-e7c-1-minors-three-test-and-comment-gaps-the-link-argument`: items 1-3 closed in Task 4 (doc_ref.rs mutation note and stale-main-row leg; `ALWAYS_REFUSED` names `update_entry_is_refused_and_writes_nothing`; the guarded-actions test checks the catalog and `.codescout/`); item 4 (the `link` rel-label order) carried; item 5 carried: the by-key rowless refusal still ends "or pass its 16-hex id" and `ROWS_STOPPED_REMEDY` does nothing for `gather`, which E7e owns (the `graft` and `move` halves are gone); item 6 (claude-plugins SKILL.md) carried, another repository.

**Promoted from:** [[2026-11-27-e7c-2-task-4-residuals-cli-move-rows-a-trivial-door-row-a]]

## Closed

Triaged 2026-11-30 at the bytes; nothing here is left to fix on its own.
1. Stale: tests/cli_doc.rs a_shared_key_is_refused_by_the_cli_naming_both_holders and a_key_nobody_holds_is_refused_by_the_cli_naming_the_scope both hold `move` rows (lines 924-927 and 970-977).
2. Stale: the `move` row is gone from doc_ref.rs a_key_in_a_field_the_action_does_not_read_is_left_alone.
3. ArtifactStore::refile dies with the artifact vector stores in E8-1 (the roadmap deletes them whole).
4. Decision, not a defect: the doc comment on adapter.rs doc_call_can_write keeps rekey_prefix un-narrowed on purpose (validating a preview costs nothing). Left as is.
5. The omission claim is stale: rekey_prefix is in ARTIFACT_WRITE_ACTIONS (write_targets.py:42-43) and in _KEY_FIELDS_BY_ACTION. The real finding is different and moved to the E8 roadmap, section "Found while executing E8-0", bullet E8-1: bundled/file-provenance.py reads catalog.db directly and degrades to UNKNOWN once rows stop being written.
6. Carried: the link rel-label order (item 4 of the E7c-1 minors entry) stays in its own entry; the gather refusal wording belongs to E7e and is closed with it; the claude-plugins SKILL.md rides with the release.
