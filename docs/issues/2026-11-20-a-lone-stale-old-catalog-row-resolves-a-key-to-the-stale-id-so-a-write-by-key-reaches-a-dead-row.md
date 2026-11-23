---
id: '9cc05c1207754967'
kind: bug
status: mitigated
title: 'a lone stale old-catalog row resolves a key to the stale id, so a write by key reaches a dead row: event_create and superseded_by record against it with no error, update fails with an absolute path and no reindex remedy'
tags:
- cluster/unclassified
closed: 2026-11-20
opened: 2026-11-20
owner: marius
severity: medium
unverified: 'Measured in unit-test fixtures (Artifact::call and resolve_doc_refs over an in-memory catalog, old and derived paths), not through the live MCP server. Not measured: how often a real session meets the window between a move made outside doc(move) and the next reindex. Root cause (write resolution over the old catalog) not addressed: E6.'
---

# BUG: a lone stale old-catalog row resolves a key to the stale id, so a write by key reaches a dead row

## Summary

When a document's file moves without `doc(action="move")` and before a reindex marks the old row missing, the old catalog holds one row with the key, at the old path. `document_id_of` resolved the key to that row's id without checking that the file exists. A write by key then targeted a dead row: `event_create` (top-level `id`, `event.also_mutates[]`) and a `superseded_by` target recorded against it with no error, and `update` failed with an error that names an absolute path and does not name `reindex`. This held even when the checkout's derived index holds the key once, at the new path, because write actions resolve over the old catalog until E6.

An interim guard now refuses such a write with the `reindex` remedy (see Fix). What stays open is the root cause: write actions resolve keys over the old catalog until E6, so a lone stale row whose file still exists at the old path still resolves, and a read by key still reaches a dead row.

## Class fit

No class in the roster fits well. The nearest, transient shared state that lies to readers, needs one session's tooling to mutate shared state for the duration of an operation; here the stale row is left behind by a move that no tool tracked, and it lies until the next reindex, not for the length of an operation. Filed as unclassified rather than forced.

## Symptom (Effect)

Fixture: `src.md` and `old/plan.md` created through `doc(create)`, then `old/plan.md` renamed to `plan.md` on disk with no reindex. The stale row is `15a14b4c43a41d94` (path `old/plan.md`); there is no row at `plan.md`.

```
PROBE A0 resolve: Ok(Object {"action": String("update"), "id": String("15a14b4c43a41d94")})
PROBE A1 also_mutates: Ok(Object {"event_id": String("01M7WFMZ77W6BSWCB974365X1Y"), ..., "text_twin": String("skipped: not a single-writer document")})
PROBE A1 mutates edges: ["15a14b4c43a41d94"]
PROBE A2 top-level id: Ok(Object {"event_id": String("01M7WFMZ79P4JZY80JVMSZAATT"), ..., "text_twin": String("skipped: document unreadable: `[[plan]]`: No such file or directory (os error 2)")})
PROBE A3 update: Err(/dev/shm/.tmpEvd0jm/mine/old/plan.md: No such file or directory (os error 2) (hint: the catalog row points at a file that is not on disk. Find the live row with doc(action="find", filter={"rel_path": {"contains": "<file name>"}}, include_archived=true)))
PROBE A4 superseded_by: Ok(Object {"event_id": String("01M7WFMZ7BYNNAQNZ3WQR4CZVC"), ...})
PROBE A4 links: [("src.md", "old/plan.md", "supersedes")]
PROBE events: 3
```

- `also_mutates: ["plan"]` records a `mutates` edge to the dead row. The foreign key holds, because the row exists, so nothing refuses.
- A top-level `id="plan"` on `event_create` records the event against the dead row. Only the text twin is skipped.
- A `superseded_by` target `plan` writes a `supersedes` link to `old/plan.md`.
- `update` fails with the absolute path of the dead file, and its hint sends the caller to `find`, not to `reindex`.

## Reproduction

At `68853b56d` (branch `feat/e4c2-contract-20261120`), a temporary test in the `tests` module of `src/librarian/tools/doc_ref.rs`. It was removed after the run.

```rust
let (_tmp, root, ctx) = fixture();
make(&ctx, "src.md", "## Src\n\nx\n").await;
make(&ctx, "old/plan.md", "## P\n\nx\n").await;
std::fs::rename(root.join("old/plan.md"), root.join("plan.md")).unwrap();
// then Artifact.call with: event_create id "src" also_mutates ["plan"]; event_create id "plan";
// update id "plan"; event_create id "src" kind superseded_by target_artifact_id "plan"
```

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib zz_probe -- --nocapture --test-threads=1`.

## Environment

Linux; the unit-test harness (`TestToolContextBuilder`, in-memory catalog, a plain session); old path (not opted in). Measured 2026-11-20.

## Root cause

`document_id_of` (`src/librarian/catalog/cite_text.rs:181`) builds its view from catalog rows only (`chosen_rows_under`, through `rows_under` at `:415-418`, which keeps a row only when its `missing_since` is null, its stored path lies at or under the root, and `scope_of` reads it as a plain path below the root: not the root itself, no `..` or non-UTF-8 component, not under `.worktrees/`; it does not check that the file exists). Line numbers in this section are those of `68853b56d`. For one holder of the key, `[rel] => view.get(rel)` (`:233`) returns that row's id. Nothing checks that the file is on disk. The two `reindex` refusals cover only a duplicate key (a stale row beside the live one, `:222-227`) and no row at all (`:238-241`). Measured 2026-11-20 with the probe above (A0 returns the stale id).

Write actions resolve keys over the old catalog (`resolve_one` in `src/librarian/tools/doc_ref.rs`; `event_create` and the other writes are not in `DERIVED_READ_ACTIONS`), so the derived index, which holds `plan.md` once, is not consulted.

`event_create` does not read the target file before recording a row and its edges, so the dead row satisfies every check (inferred from the A1, A2 and A4 results; the code path in `src/librarian/tools/event_create.rs` was not re-read for this file).

## Evidence

### The probe output

Quoted under Symptom.

### The plan claim it contradicts

`docs/superpowers/plans/2026-11-20-artifact-identity-plan-e4c2-contract.md`, Review Focus 6: "A key unique in `derived.db` while the old catalog holds a stale row with the same key, or no row: a write by key is refused with the old resolver's text, which names `reindex`." This is true for a stale row beside a live row and for no row. It is false for a lone stale row, the case here. The pin `a_key_unique_in_the_derived_index_with_a_stale_old_row_is_refused_with_the_reindex_remedy` (`src/librarian/tools/doc_ref.rs`, since renamed, see Tests added) covered only the two refused cases.

## Hypotheses tried

1. **Hypothesis:** a key in `also_mutates` with only a stale row records a `mutates` edge to a dead row with no error. **Test:** probe A1. **Verdict:** confirmed. **Evidence:** "The probe output".

## Fix

Interim guard (ruling P17, E4c-2 final fix wave F2). `document_id_of` (`src/librarian/catalog/cite_text.rs`) takes a `KeyUse`. For `KeyUse::Write`, the single-holder arm refuses a row when no file is at its path: neither at the row's own path (`<root the row lies under>/<rel>`) nor at the same repository-relative path in the session's checkout (`worktree_root`, where a worktree session's write to a main row lands on its overlay shadow, `worktree::resolve_write_target`). The refusal is plain (`neutral_refusal`), names the repository-relative path and the remedy shared with the duplicate-key and no-row arms (`REINDEX_AND_RETRY`):

```
the key `plan` names a catalogued document whose file old/plan.md is not on disk; if it was moved or deleted, run librarian(action="reindex") and retry, or pass the 16-hex id of the document you mean
```

`doc_ref::key_use_of` gives `KeyUse::Read` for `get`, `graph`, `state_at`, `event_list` and `gather`, and `KeyUse::Write` for every other action of `key_fields` (including the `delete` and `rekey_prefix` previews); `resolve_event_refs` (`also_mutates`, a `superseded_by` target) always resolves for a write. Reads are not refused: before the guard, `get` by the key of a lone stale row answered `Ok` with the row and a `body_error` naming the missing file, and `event_list` answered `Ok` (measured 2026-11-20 with a temporary probe in `src/librarian/tools/doc_ref.rs`); both still do.

Not addressed (owner: E6, which flips write resolution to the derived index): write actions still resolve keys over the old catalog. The guard does not catch a lone row whose file still exists at the row's path while the document the caller means lies elsewhere.

## Fix provenance

- **SHA:** `0c6e184e8` (`feat/e4c2-contract-20261120`)
- **patch-id:** `aa5141269eb6ec8783671440d44fd6ab4293ff40`

## Tests added

- `librarian::tools::doc_ref::tests::a_write_by_a_key_whose_one_old_row_has_no_file_is_refused_with_the_reindex_remedy` (`src/librarian/tools/doc_ref.rs`): this file's reproduction through `Artifact::call` (old path). `event_create` with `also_mutates ["plan"]`, with top-level `id` `plan`, `update` with `id` `plan`, a `superseded_by` target `plan` and `link` with `dst_id` `plan` are each refused with the text above, and no event, `mutates` edge or link is recorded. `get` by the key still answers with `body_error`. Control: with the file back at the row's path, `update` by the key resolves to the row. Red before the guard (the first case recorded an event).
- `librarian::tools::doc_ref::tests::a_write_by_a_derived_unique_key_is_refused_while_its_old_rows_are_two_none_or_gone` (renamed from `a_key_unique_in_the_derived_index_with_a_stale_old_row_is_refused_with_the_reindex_remedy`): on the derived path, a key the derived index holds once is refused for `update`, `append_entry`, `event_create` and `delete` when the old catalog holds it twice, not at all, or once at a gone path; `gather` (a read) still resolves.
- `librarian::catalog::cite_text::tests::a_write_refuses_a_lone_row_with_no_file_in_either_checkout` (`src/librarian/catalog/cite_text.rs`): plain and worktree sessions; a main row whose file is only in the worktree resolves for the worktree session's write and is refused for a plain session of main. Mutation-checked: without the session-checkout operand the test is red.

## Workarounds

Run `librarian(action="reindex")` after moving a file by hand, or move files with `doc(action="move")`. Pass the 16-hex id of the live row when one exists.

## Resume

The interim guard is in. The remaining work is E6's: resolve write actions over the derived index. Re-run the tests under Tests added after E6 lands; the guard may then be removed with `KeyUse`.

## References

- Related, different case: `docs/issues/archive/2026-11-02-doc-by-id-fails-with-a-bare-enoent-when-the-catalog-row-points-into-a-removed-worktree.md` (a row into a removed worktree, read by its id; here a file moved inside the checkout, one row, read by a key that is unique in `derived.db`).
- Related, different case: `docs/issues/2026-11-02-the-catalog-keeps-the-rows-of-a-removed-worktree-two-still-open-for-bugs-main-calls-fixed-and-wontfix.md` (rows of a removed worktree; here no worktree is involved, and the row is not yet marked missing).
- Found during E4c-2 Task 6 (the Task 6 report was in the git-ignored SDD workspace, removed after the landing; the facts are restated above).
