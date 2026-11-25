---
kind: entry
status: fixed
title: The CLI answer of add, edit and now drops bytes and entry_cap, so the agent of this repository never sees the size of an entry against its cap
anchors:
- src/cli/boxes/write.rs sha256:3e24814b0e79b1ae76beeeb5210f03aa64f1de3f85c8d0636eac286a2b7a1633
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-25 open -> fixed codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
severity: low
status_since: 2026-11-25
---

**Summary:** B3 (commit `638af9741`) and the ADR (S1.5 c) say every write answer names its size against the cap (`<used> of <cap>`). The MCP answer carries `bytes` and `entry_cap`. The CLI route drops both. This repository writes boxes through the CLI (`[librarian] doc_over_mcp = false`), so the agent that most needs the number does not see it.

**Symptom:** `codescout box capped add ...` prints the key and, for a split, the `split:` line, and no size. `src/cli/boxes/write.rs` `file()` builds the JSON answer from `done`, `box`, `key`, `path`, `pending`, `split`, `children` and `related`, and never copies `created["bytes"]` or `created["entry_cap"]`. `src/cli/boxes/write/rewrite.rs` (the `box_now` and `box_edit` answers) uses the answer only to locate the entry. A grep of `src/cli` for the two fields finds no copy of them from a write answer.

**Reproduction:** `PROBE_DIR=/tmp/p bash docs/research/data/2026-11-25-phase-b-review/probe.sh d 'Big' docs/research/data/2026-11-25-phase-b-review/b-exact.txt 200` prints the key and the `split:` line and no size. Read again by the controller on 2026-11-25 at the tip of `experiments`.

**Root cause:** the fields were added to the answer of the domain function, and the CLI builds its own answer from named fields.

**Evidence:** the Opus review of phase B, finding I4 (`docs/research/data/2026-11-25-phase-b-review/2026-11-25-phase-b-review.md`).

**Fix:** none yet. For a box that sets `entry_cap`, print one line `bytes: <used> of <cap>` after the key, in text and in `--json`; a box without a cap prints nothing new (the IRON LAW of token economy).

**Tests added:** none.

## Fix provenance

- **SHA:** `4d70004f4b7473d6a057fb7c4bcbf5a6893274e0` (`experiments`)
- **patch-id:** `24d385e6f3b02eabba01acbc668951a3dfad27e4`
- **SHA:** `b27a612d70e848c39bba5fe5ae8bf2ed18cc732f` (`experiments`)
- **patch-id:** `46fb171833b3c71abe6e46318a3aeb4ea547706f`

## Closed

Fixed by `4d70004f4` and its test update `b27a612d7`: in a box with an `entry_cap`, the text answer of `add`, `edit` and `now` prints `bytes: <used> of <cap>` once, after the key line, and the JSON answer carries `bytes` and `entry_cap`; a split `add` reports the size of the index entry; a box without a cap prints exactly what it printed before (pinned by whole-output tests). Regression: the `a_cap` and `a_split_add_names_the_size` tests in `src/cli/boxes/write.rs` and `write/rewrite.rs`, and the integration test `core_add_over_the_cap_files_the_children_and_commits_them_with_the_index` in `tests/cli_box.rs`. Not covered: `close` and `edit --title/--field` print no size line (they do not change the body). The one-byte difference between the add and the edit measure is a separate bug. Gate green 2026-11-25.
