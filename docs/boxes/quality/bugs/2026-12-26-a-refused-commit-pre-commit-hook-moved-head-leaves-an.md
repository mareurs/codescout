---
kind: entry
status: open
title: A refused commit (pre-commit hook, moved HEAD) leaves an automatically promoted entry outside git with its scratch source closed
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
severity: med
status_since: 2026-12-26
---

**Summary:** the automatic promotion of a bare `codescout box` files the entry, marks the scratch entry `promoted`, and only then commits. When git refuses the commit, the entry is an untracked file, the source is terminal, and nothing retries. The line still says `promoted 1, left open 0`.

**Measured (2026-12-26, binary of `feat/promote-ruling` at `cc8649b69`, throwaway repository):** ledger committed, a pre-commit hook that refuses. Stderr: `not committed: git commit refused: pre-commit hook`; source `promoted`; the clone held nothing.

**By reading, not run:** a HEAD that moves during the commit and a drift guard that starts to refuse after it was asked end the same way. A write lock held by another process is safe: the step stops before it files.

**Why it matters:** claude-plugins has a pre-commit guard that refuses text with a private word. A refused promotion there is the case where the entry must not be lost and must not look committed.

**Sibling:** [[2026-12-26-the-root-view-marks-a-scratch-entry-promoted-although-its]] (the ledger readme is not in git); its fix asks before it files, which cannot foresee a refusal of the commit itself.

**Fix (proposal):** in the automatic step mark the source only after the commit held the file; `filed_before` already finds the filed entry at the next view, and since `cc8649b69` it closes the source only when git holds it. The line then names the refusal.

**Test to add:** a refusing pre-commit hook: the source stays open; hook removed and the file committed: the next view closes the source and files no second entry.
