---
kind: entry
status: open
title: 'bundled/ move: claude-plugins still tells agents to run scripts/file-provenance.py, and the fix needs a plugin release'
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
status_since: 2026-11-23
topics:
- bundled-folder
---

Found by the final whole-branch review of the `bundled/` move (merged as `58df8c279`). The claude-plugins repo is outside that branch.

- `codescout-companion/hooks/pre-edit-dirty-check.mjs:124` prints `./scripts/file-provenance.py ${rel}    # codescout repo`. After the move an agent that follows it gets "No such file". The tests match only the substring `file-provenance.py` (`tests/test-pre-edit-dirty-check.sh:69`, `hooks/pre-edit-dirty-check.test.sh:130`), so a one-line change suffices.
- `codescout-companion/docs/session-context.md:35,86` name the old paths.
- The fix needs a companion plugin version bump through `release.sh` and a seed into all four profile caches (`bump-cache.sh`). Not done: it is the operator's release.
- Already fixed locally (claude-plugins `8396878`, not pushed): `tests/test-session-context-contract.sh` finds the consumer module in `bundled/` or `scripts/`.

Close when the companion plugin names `./bundled/file-provenance.py` (or the layout-neutral path) and its release is seeded.
