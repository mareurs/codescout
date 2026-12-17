---
kind: entry
status: promoted
title: box migrate --apply cannot rewrite a path that code builds from segments, so a live hook lost its box
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:f0b4b448-c365-443f-94e2-6926690d6ead'
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened:** In claude-plugins, `codescout box migrate --apply` moved `docs/trackers/streams/hygiene` to `docs/boxes/codescout/hygiene` and rewrote 87 citations in 49 files, with 0 problems in the dry run. `codescout-companion/hooks/session-start.mjs:253` built the path as `join(root, 'docs', 'trackers', 'streams', 'hygiene')`, so no text match found it. The hygiene nudge silently read an empty folder, and `session-start.test.sh` failed 9 checks in the post-migration run. The test helper `hbox_reset` had the same old path in a `rm -rf`.

**What I did:** Changed both to the new path (commit 1329122 in claude-plugins). Found it only because I ran the full suite after the migration.

**Worth keeping:** The dry run cannot see paths assembled at run time. After `--apply`, grep code for the old segments (`'trackers'`, `'ledgers'`, `'streams'`) and run the whole test suite before the next step. A dry-run line such as "code that names old path segments" would catch it.

## Closed

**Promoted to:** [[2026-12-17-box-migrate-apply-cannot-rewrite-a-path-that-code-builds]]
