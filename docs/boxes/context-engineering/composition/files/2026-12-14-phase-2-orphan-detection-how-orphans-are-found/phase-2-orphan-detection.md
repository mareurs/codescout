## Phase 2 — Stale-Project Cleanup

1. List `.codescout/projects/*/` directories.
2. Intersect with the live project list from Phase 1.
3. Orphans = directories not in the live set.
4. For each orphan, read the most-recent mtime under `<orphan>/memories/`.

