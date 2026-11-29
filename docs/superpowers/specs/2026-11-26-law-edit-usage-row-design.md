---
anchors:
- src/cli/boxes/entry_facts.rs#before sha256:fa2260aed471eff1ec847e9e5db452b60387a926d96a2ad983100c5eab36d143
- src/cli/boxes/entry_facts.rs#object sha256:59c88e8dc4ce658dc6ba3cee9d1f090c29f7cc29462aa91249f0f44a055259fc
- src/cli/boxes/entry_facts.rs#anchors_state sha256:2ff8bcc0d91572dc83a1e7dcbd29a5034a255427f5423a3309a3f7282719cc17
- src/cli/boxes/mod.rs#record_box_run sha256:8b32960ceccf1cc180da577e4d364570958e5c1bb3a8c00c0411d71422f366ac
- src/librarian/lifecycle/timeline/mod.rs#anchor_reasons sha256:31d12b6545c076bfa186705931e7a5c2b4edea40ab09e0f5f599b1a3d2fac751
---

# A box verb that edits an anchored entry records what it edited in its usage row

Date: 2026-11-26. Size: a small project (about 300 to 400 lines with tests). Status: awaiting approval.

## Intent

The operator wants to see how the system behaves when a `law` changes. A law is a standing rule. It changes by amendment and not by succession, so an edit of a law is rare and worth studying. Today the `call:box` row of a verb names the box key, the verb and the arguments. It does not name the kind of the entry, its status, or whether its anchors were stale. The operator cannot answer "does a law edit come with a stale anchor?" from the table.

## Goals

- One `call:box` row per run, as today. When the verb is `edit`, `now`, `reaffirm`, `close` or `supersede`, and the entry is of a kind its box anchors, the row's `input_json` gains an `entry` object.
- The CLI writes it. The agent types nothing new, reads nothing new, and sees no change in stdout or in the exit code.
- The result is deterministic. The same entry and the same working tree give the same object.
- `law` is a filter at query time: `json_extract(input_json,'$.entry.kind') = 'law'`. No kind name is hard-coded.

## Non-goals

- No new table, no new column and no new tool name. A test pins the table set. A new tool name changes the meaning of every `GROUP BY tool_name` reader (door plan, ruling R1).
- Creation (`add`) is not logged. It is one extra verb in the list if the operator wants it later.
- An edit outside codescout is not seen. A direct `edit_file` on a law file is already an `edit_file` row whose input names the path, and a query on that path finds it.
- No refusal of an in-place edit of a law. The operator decided this on 2026-11-26: log it, do not block it.
- The judge generalisation (the one-concept spec) is a separate change. This work does not depend on it.

## Anti-goals

- A log write that slows a verb noticeably, or fails a verb. A failure must leave no row and change nothing else.
- Fields that an agent could set or influence.

## Constraints (verified on 2026-11-26)

- The row is written once, in `record_box_run` (`src/cli/boxes/mod.rs:1057`), called once from `run()` at line 1128. `usage_input` builds its `input` as `{key, verb, args}`.
- `record_run` (`src/usage/door.rs:267`) stores that object as `input_json` and writes nothing when `usage.db` is not a file.
- `open_db` creates exactly two tables. A test pins that set.
- Anchor state comes from `load::hash_in_worktree(root, target)`, as `judge_box` uses it (`timeline.rs:618`).

## Approaches

1. **Add the facts to the existing `call:box` row. Chosen.** No schema change, no reader change, one row per call.
2. A separate `law:edit` row. Rejected: a new tool name shifts the existing readers.
3. Log at the `call:doc` layer. Rejected: that row holds the hashed id, not the kind.

## Design

The `entry` object has these keys. Names are my call; the builder may refine them.

- `kind`: the entry kind, from its frontmatter.
- `status_from` and `status_to`: the status before and after the run.
- `anchors_before`: `stale`, `fresh` or `none`, judged before the run. `stale` means at least one anchor hash differs from the working tree or its target is gone.
- `anchors_after`: the same, judged after the run.

Flow, inside `run()` and `record_box_run`:

1. Before the verb runs, for the five verbs and a box key, a pre-run step reads the readme and the entry named by the first argument. If the entry's kind is in the box's `anchored_kinds`, it records kind, status and `anchors_before`.
2. After the verb runs, the same step reads status and `anchors_after`.
3. `record_box_run` adds the object to `input` before `record_run` writes the row.

Any failure in steps 1 to 3 drops the object and keeps the row as today. The anchor check is the loop now inside `own_reasons` (`timeline/mod.rs`), extracted into one function that both callers use.

## Left to the builder

- Where the pre-run step lives (a small new module is suggested).
- How the entry is resolved from the first argument (the same resolution the verbs use).
- Whether a failed run (exit code not 0) still records `anchors_before`. The suggestion is yes, with `status_to` equal to `status_from`.

## Known limits

- The pre-run read is not atomic. If a peer session writes the entry between the read and the run, `status_from` may be stale. This is accepted and stated in `docs/PROBES.md`.
- A box verb that moves or archives an entry (`promote`, `end`) is not in the list.

## Tests

- `cli_box`: an `edit` on a law with a stale anchor writes a row with `kind`, both statuses and `anchors_before = stale`.
- `cli_box`: `reaffirm` of a stale law writes `anchors_after = fresh`.
- A box without `anchored_kinds` for the entry's kind writes the row as today, with no `entry` object.
- No `usage.db`: no row, same stdout, same exit code.
- A failed verb writes a row.
- A unit test of the extracted anchor check, with the three states.
