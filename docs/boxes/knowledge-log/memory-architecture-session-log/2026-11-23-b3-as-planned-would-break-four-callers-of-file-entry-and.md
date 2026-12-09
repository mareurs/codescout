---
kind: entry
status: done
title: B3 as planned would break four callers of file_entry and leave the children of a split uncommitted on the CLI route
closed: 2026-11-23
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
archived: 2026-11-30
---

## F-9 — B3 as planned would break four callers of file_entry and leave the children of a split uncommitted on the CLI route

**Valid:** dated 2026-11-23

**Observed:** Scout and build of B3 on `experiments` at 642463daf. Four differences from the plan:

1. The plan has a split `add` answer `{"index": <create answer>, "children": [...], "split": "..."}`. `file_entry` has five callers that read its answer as one created entry (`created["key"]`, `created["abs_path"]`): `box_add`, `file_decision`, `box_supersede_tracked` (`src/memory/intent/decisions.rs`), `promote` (`src/cli/boxes/promote.rs`) and the CLI `file` (`src/cli/boxes/write.rs`). A new top-level shape would break each. B3 answers the create answer of the index entry, plus `children` and `split`, so every caller names the index entry as before.
2. The plan gives `rewrite_entry` no new parameter. It has two more callers in `decisions.rs` (supersede, reaffirm) and the split itself calls it for the `**Part of:**` line. It takes `cap: Option<u32>` after `status` and returns the byte count of the new body; the callers in `decisions.rs` pass `None`, so a supersede or a reaffirm is not refused by the cap.
3. The plan lists tests in `src/memory/intent/boxes.rs` only. The CLI `file` created `vec![rel]`, the index file alone, so a `commit: new-entries` box left the children untracked and unlisted. B3 adds them to the files the run created and prints `split: <n> sections over the cap of <cap> B became child entries: <keys>` after the key (JSON: `split`, `children`). Test: `core_add_over_the_cap_files_the_children_and_commits_them_with_the_index` in `tests/cli_box.rs`, with a real git repository.
4. A refusal of the cap after a split started names every key written so far (`after_writes`). The plan asks for that; the index body is also checked against the cap before the first write, by an estimate (`2 * title + 24` bytes per part), because its true size needs the child keys.

**Resolution:** All four are in the B3 commit. Two test mistakes of mine, both fixed before the commit: an `old_string` that occurred 100 times, and two boxes whose notes had one title (keys are repository-wide).

**Index row:** | F-9 | 2026-11-23 | med | plan-drift | fixed-verified | **B3 as planned would break four callers of file_entry and leave the children of a split uncommitted on the CLI route** |
