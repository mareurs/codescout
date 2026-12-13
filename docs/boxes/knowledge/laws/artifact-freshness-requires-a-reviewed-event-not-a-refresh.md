---
kind: entry
status: in-force
title: Artifact Freshness Requires a `reviewed` EVENT — Not a Refresh
anchors:
- src/librarian/freshness.rs sha256:accd95a949609d20b1def7062465dbad50c11d5897de19d906742260c831fe94
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-12-13 in-force confirmed codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
revisit_by: 2027-02-21
status_since: 2026-12-13
---

- Symptom: `freshness` of `codescout call doc '{"action":"get",…}'` stays `"unknown"` however many `commit_refresh=true` updates land.
- Cause: `freshness::compute` (`src/librarian/freshness.rs`) returns Unknown whenever `latest_reviewed_at` is absent. `commit_refresh` feeds only the `provenance` keys (`refreshed_at_commit`, `commits_behind_head`).
- Remedy: emit `codescout call doc '{"action":"event_create","event":{"kind":"reviewed"},…}'` after an actual content review. The event records `content_sha256`, the digest of the document's text outside its event sections. Freshness is then `fresh` while that text is unchanged and `stale` once it differs, so a later note, a fresh clone or a replay does not change the answer. A `reviewed` event with no `content_sha256` is judged by file mtime against the event's time.
- Found on the W3 audit-log retrofit (2026-07-05).

## Reaffirmed

2026-12-13: Remedy line rewritten in 7cffd139c: freshness compares the `content_sha256` a `reviewed` event records with the digest of the text outside the event sections; a review with no digest keeps the mtime rule.
