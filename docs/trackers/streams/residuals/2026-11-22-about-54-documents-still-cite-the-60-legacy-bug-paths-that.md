---
kind: entry
status: open
title: About 54 documents still cite the 60 legacy bug paths that moved into the bugs box
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
status_since: 2026-11-22
---

The 60 citations that the commit hook counted in 54 documents are repointed in commit `7a8154891`. The commit message says "97 by the repoint verb, 25 by hand"; the measured split is 83 citations through the door and 38 by hand.

**Still open:** 34 files outside `docs/` cite the old names. They are source comments (`src/librarian/...`, `src/prompts/...`, one bug cited twelve times), memories and the anchors files that point at the old paths, two scripts, and the audit log (never edited). Source comments in `src/prompts/mod.rs` sit inside strings that tests may read, so they need a build and the gate, not a text pass.

**Resume:** run `git grep -n -F <old stem> -- ':!docs'` for the stems in `codescout py .codescout/scripts/repoint.py`'s input, change the source comments in one commit with the gate, and update the memory anchors with the memory tool.
