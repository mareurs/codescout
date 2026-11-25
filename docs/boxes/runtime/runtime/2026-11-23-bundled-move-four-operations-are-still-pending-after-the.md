---
kind: entry
status: open
title: 'bundled/ move: four operations are still pending after the merge'
created: 2026-11-23
entry_kind: note
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
status_since: 2026-11-23
topics:
- bundled-folder
---

Not done at the merge of `58df8c279`, because each needs the operator or a quiet machine:

1. `./scripts/rb.sh`, then `/mcp`: the installed binary still trusts only `./scripts/fmt-mine.sh` and verifies `root/scripts/*` until it is rebuilt; a native-proof session running `./bundled/fmt-mine.sh` is treated as an unverified shell (fails closed). The peer notice 212 says so.
2. Re-seed the four profile plugin caches (`claude-plugins` `scripts/bump-cache.sh`): commit `c3515bc` excludes `.codescout/` from the copy, but the caches still hold the copied `usage.db` and five other files until the next seed.
3. Push: claude-plugins `main` is ahead of `origin/main` (including `c3515bc` and `8396878`), and codescout `experiments` carries the five `bundled/` commits. Nothing was pushed.
4. `CHANGELOG.md` `[Unreleased]` has no line for the move itself (the packaged crate ships its embeds; the trusted formatter command is now `./bundled/fmt-mine.sh`). The file has peer edits in the shared checkout; add the line by exact pathspec when it is clean.

Related bugs (own entries): the packaged crate does not compile (fixed by the move), `codescout-embed` unbumped (6 errors remain in a packaged build), the trusted formatter leaves three imports unverified, two clippy reds on `experiments`, the red `migrating-trackers` test.

Close when 1 to 4 are done.
