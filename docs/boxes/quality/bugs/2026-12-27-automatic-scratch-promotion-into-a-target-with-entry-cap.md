---
kind: entry
status: open
title: Automatic scratch promotion into a target with entry_cap splits the entry and cannot settle via filed_before if its commit is refused
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-27
anchors:
- src/cli/boxes/scratch.rs sha256:807e80ea5af8c074d54ce527e38604008bab8ca96c03b214d46d45b140c87e78
---

**Summary:** When an automatic scratch promotion targets a collection with `entry_cap` and a body with two or more `##` sections, `file_split` (`src/memory/intent/boxes.rs`) writes child entries plus a parent index entry, and the trailing `**Promoted from:**` line lands in the last child section instead of on the index entry. If the commit is refused, `filed_before` (`src/cli/boxes/scratch.rs`) only scans entries matching the source's title (the index), so later views try to file again and hit `holds a live entry with this title` with no commit command even after the files are committed. Even if `**Promoted from:**` lands on the index (e.g. a trailing `## Relations`), `entry_unsettled` only checks the index path, leaving child entries unchecked.

**Impact:** Low in this repository (no default promote target sets `entry_cap`), but reachable in repositories that configure `entry_cap` on a promotion target.

**Origin:** Spotted during adversarial review of `fix/scratch-promote-commit-order` (`d42d31e8b` I2, plus Minor 1/2 on `covered_by_batch_record`: tightening `covered_by_batch_record` to require `batch::judge(...) == Verdict::Eligible` and adding a test for unrecorded edits after a recorded entry).

**Fix:** Keep `**Promoted from:**` on the parent index entry during `file_split`, and check all split child paths (not only the index entry) in `entry_unsettled` / `uncommitted_after_add`.
