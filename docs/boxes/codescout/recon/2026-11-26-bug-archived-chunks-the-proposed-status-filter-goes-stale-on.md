---
kind: entry
status: open
title: 'bug-archived-chunks: the proposed status filter goes stale on unchanged chunks and misses box entries'
created: 2026-11-26
entry_kind: friction
log:
- '2026-11-26 open created codescout:4d587796-97c7-4017-a03b-fa6004d082db'
status_since: 2026-11-26
---

**What happened:** the bug `2026-11-26-semantic-search-returns-chunks-of-archived-documents-files` proposes "archived = status archived OR path segment archive/". The code disagrees in two places.
- `src/retrieval/sync.rs` `stream_index` (L718-727): `chunk_id` = project + path + start_line + content_hash, and a chunk whose id the server already holds is skipped (`continue`). A payload flag derived from frontmatter `status` would therefore stay stale on chunks 2..n when only the frontmatter changes. A flag derived from the path stays fresh, because a move changes every chunk id.
- `docs/boxes/**` holds no `archive/` directory, and `docs/boxes/quality/bugs` holds 0 files with `status: archived` (73 `fixed`, 7 `mitigated`, 2 `wontfix`, 18 `zombie`). The rule never reaches closed box entries.
- Verified: in `docs/issues/archive/`, 1065 files hold `status: fixed` and 47 hold `status: archived`, so a status-only rule misses about 96% of that directory.
- Verified: `CodePayload` (`src/retrieval/payload.rs`) has no status or archived field. Existing chunks need a reindex for any new flag.

**What I did:** read the code only; no source change. The finding goes to the user before any fix.

**Worth keeping:** a payload field must derive from what the chunk id encodes (path, content), or the chunk id must encode it too.
