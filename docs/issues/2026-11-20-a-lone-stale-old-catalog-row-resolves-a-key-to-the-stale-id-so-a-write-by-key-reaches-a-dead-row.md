---
id: '9cc05c1207754967'
kind: bug
status: open
title: 'a lone stale old-catalog row resolves a key to the stale id, so a write by key reaches a dead row: event_create and superseded_by record against it with no error, update fails with an absolute path and no reindex remedy'
tags:
- cluster/unclassified
opened: 2026-11-20
owner: marius
severity: medium
unverified: 'Measured in a unit-test fixture (Artifact::call over an in-memory catalog, old path), not through the live MCP server. Not measured: how often a real session meets the window between a move made outside doc(move) and the next reindex, and the same probe on a derived-path (opted-in) context, which the code says resolves writes the same way.'
---

# BUG: a lone stale old-catalog row resolves a key to the stale id, so a write by key reaches a dead row

## Summary

When a document's file moves without `doc(action="move")` and before a reindex marks the old row missing, the old catalog holds one row with the key, at the old path. `document_id_of` resolves the key to that row's id without checking that the file exists. A write by key then targets a dead row: `event_create` (top-level `id`, `event.also_mutates[]`) and a `superseded_by` target record against it with no error, and `update` fails with an error that names an absolute path and does not name `reindex`. This holds even when the checkout's derived index holds the key once, at the new path, because write actions resolve over the old catalog until E6.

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

`document_id_of` (`src/librarian/catalog/cite_text.rs:181`) builds its view from catalog rows only (`chosen_rows_under`, through `rows_under` at `:415-418`, which drops rows with `missing_since` set and nothing else). For one holder of the key, `[rel] => view.get(rel)` (`:233`) returns that row's id. Nothing checks that the file is on disk. The two `reindex` refusals cover only a duplicate key (a stale row beside the live one, `:222-227`) and no row at all (`:238-241`). Measured 2026-11-20 with the probe above (A0 returns the stale id).

Write actions resolve keys over the old catalog (`resolve_one` in `src/librarian/tools/doc_ref.rs`; `event_create` and the other writes are not in `DERIVED_READ_ACTIONS`), so the derived index, which holds `plan.md` once, is not consulted.

`event_create` does not read the target file before recording a row and its edges, so the dead row satisfies every check (inferred from the A1, A2 and A4 results; the code path in `src/librarian/tools/event_create.rs` was not re-read for this file).

## Evidence

### The probe output

Quoted under Symptom.

### The plan claim it contradicts

`docs/superpowers/plans/2026-11-20-artifact-identity-plan-e4c2-contract.md`, Review Focus 6: "A key unique in `derived.db` while the old catalog holds a stale row with the same key, or no row: a write by key is refused with the old resolver's text, which names `reindex`." This is true for a stale row beside a live row and for no row. It is false for a lone stale row, the case here. The pin `a_key_unique_in_the_derived_index_with_a_stale_old_row_is_refused_with_the_reindex_remedy` (`src/librarian/tools/doc_ref.rs`) covers only the two refused cases.

## Hypotheses tried

1. **Hypothesis:** a key in `also_mutates` with only a stale row records a `mutates` edge to a dead row with no error. **Test:** probe A1. **Verdict:** confirmed. **Evidence:** "The probe output".

## Fix

Open. Owner plan: E6, which flips write resolution to the derived index; the derived resolver resolves `plan` to `plan.md`. Until then, `reindex` is the remedy only in the two cases the code refuses (duplicate key, no row). For a lone stale row a reindex probably helps too: it marks the old row missing, and `rows_under` drops rows with `missing_since` set (inferred from `src/librarian/catalog/cite_text.rs:418` and the rows of bug `bad49b228663df9a`; not measured). Nothing tells the caller so. A smaller interim fix, if wanted before E6: in `document_id_of`, refuse a single holder whose file is not on disk with the `reindex` text.

## Tests added

N/A: not fixed. The probe above is the reproduction.

## Workarounds

Run `librarian(action="reindex")` after moving a file by hand, or move files with `doc(action="move")`. Pass the 16-hex id of the live row when one exists.

## Resume

Re-run the probe on a derived-path context (`opted_in` plus `ctx_at(.., true)` in `src/librarian/tools/doc_ref.rs` tests) to confirm that the write resolves the same way there. Then decide whether the interim check in `document_id_of` is worth landing before E6.

## References

- Related, different case: `docs/issues/archive/2026-11-02-doc-by-id-fails-with-a-bare-enoent-when-the-catalog-row-points-into-a-removed-worktree.md` (a row into a removed worktree, read by its id; here a file moved inside the checkout, one row, read by a key that is unique in `derived.db`).
- Related, different case: `docs/issues/2026-11-02-the-catalog-keeps-the-rows-of-a-removed-worktree-two-still-open-for-bugs-main-calls-fixed-and-wontfix.md` (rows of a removed worktree; here no worktree is involved, and the row is not yet marked missing).
- Found during E4c-2 Task 6: `.superpowers/sdd/2026-11-20-artifact-identity-plan-e4c2-contract/task-6-report.md`.
