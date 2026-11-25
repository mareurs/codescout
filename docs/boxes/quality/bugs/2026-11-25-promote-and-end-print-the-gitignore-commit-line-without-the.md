---
kind: entry
status: fixed
title: promote and end print the .gitignore commit line without the warning of other uncommitted .gitignore changes
anchors:
- src/cli/boxes/promote.rs sha256:be437108ce54c3d935be8aea40057105dd34346f447d5d62cfdf88a55adaee85
- src/cli/boxes/end.rs sha256:7aef40f19026cf2607f41d3d06e0f574946bd5846ad38f7bf11fe2555c41a123
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** 68b5be1f9 adds a one-line warning to the note of the `.hidden/` append (`box new`, the skeleton, `--attach --hidden`) when `.gitignore` holds changes no commit has, because the printed pathspec commit of `.gitignore` takes them too. `promote` (`answer`, promote.rs, `HIDDEN_ADDED` push) and `end` (`gitignore_lines` / `gitignore_field`, end.rs) print the same `git add -- .gitignore && git commit … -- .gitignore` line with the bare `HIDDEN_ADDED` note, so a peer's edit still rides into it silently there.

**Reproduction:** not run; read from the code at 68b5be1f9: both answers push `HIDDEN_ADDED` and never call `files::hidden_added_note`.

**Fix:** carry a `gitignore_dirty` bool beside the `gitignore` bool of `Done` (promote) and `Moved` (end), set from `files::gitignore_has_other_changes(root)` when the line was appended, and print `files::hidden_added(dirty)` in place of `HIDDEN_ADDED`.

**Resume:** make `gitignore_has_other_changes` and `hidden_added` `pub(super)`, then the fix above with one test per verb.

## Fix provenance

- **SHA:** `5ef71e285cba873b9f9fe2189c602989387e46b4` (`experiments`)
- **patch-id:** `42288198aa1ac5412aace1a1e69c3154e680bea4`

## Closed

promote (Done) and end (Moved) carry gitignore_dirty from files::gitignore_dirty and print files::hidden_added(dirty) in text and --json. Reproduced on HEAD first; the entry was right. Fixed in 5ef71e285.
