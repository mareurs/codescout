---
kind: entry
status: done
title: A verify that reads the old file from HEAD cannot run after the commit that removes it
closed: 2026-12-17
created: 2026-11-25
entry_kind: lesson
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (E7b-3 Task 3):** `ledger-to-box.py verify` read the old tracker with `git show HEAD:<path>`. The commit that moves the ledger deletes that file, so `verify` failed with exit 128 right after the commit, which is the moment you most want a second proof.

**Fix:** `head_text` reads `HEAD:<path>` and, when the file is gone, the commit before its removal (`git rev-list -n1 HEAD -- <path>`, then `<sha>^:<path>`). Commit `bda787d2a`.

**Rule:** a proof of a move must read both sides from places that outlive the move: the old text from git history, the new text from the box. Run `verify` again after the commit and cite that result, not the one before it.

## Closed

Swept 2026-12-17. The fix commit bda787d2a exists. The skill still says check exits 2 after the commit, so the general rule has no other carrier.
