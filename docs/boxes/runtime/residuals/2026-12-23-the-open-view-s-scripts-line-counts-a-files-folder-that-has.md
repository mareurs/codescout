---
kind: entry
status: done
title: The open view's scripts line counts a files/ folder that has no entry as an entry; check reports the folder
closed: 2026-12-23
created: 2026-12-23
direction: box
entry_kind: decision
log:
- '2026-12-23 done created codescout:64c1a07b-5fc9-4a4c-ac1f-7aab0395b0e4'
source: docs/superpowers/specs/2026-12-23-collection-names-its-scripts-design.md
status_since: 2026-12-23
anchors:
- src/cli/boxes/script_index.rs sha256:5fada6a72679cea731b5d77a4ff66e16e38c272342a4a3e28f23ce1c4dc03ad5
---

**Decision.** `entry_scripts` in `src/cli/boxes/script_index.rs` counts every folder below `files/` that holds a script and does not ask whether an entry has that key. A folder `files/orphan-key/` with a script therefore raises both numbers of the line `scripts: N in the files of M entries`. Built in `1b715555b` and `655627e9b`.

**Reason.** Such a folder is a fault of the box, and `codescout box <collection> check` already reports it by path (`no entry of this box has the key ...`, `src/cli/boxes/files.rs`). To leave it out, the count would have to match folder names with the entry keys, archived entries included: a second copy of the check's rule, for a state that should not last.

**What it costs.** While an orphan folder with a script exists, the line promises a path that `show <that key>` does not print: it answers NOT DONE. The review of the branch saw this in a scratch copy. On 2026-12-23 no `files/` folder in `docs/boxes` lacks its entry.

**Rejected.** Matching the folders with the entry keys (above). A note about orphan folders in the open view: `check` is the one place that reports them.

**Reverse it if** an agent is misled by the count, or if orphan folders stay in a box although `check` reports them.
