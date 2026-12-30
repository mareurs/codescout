---
kind: entry
status: done
title: 'shared sqlite-vec store: a member with two names can read another project''s index with no note'
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-30 open created codescout:6b089b00-5784-4142-aee1-238608e510bd'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: two-names-hints
status_since: 2026-12-30
---

With one CODESCOUT_SQLITE_DIR and members a/app (indexed) and b/app, a search from b/app returns files of a/app and no hint: other_index_owner (src/retrieval/client.rs) answers None for sqlite-vec. Run by the review of the branch two-names-hints. With Qdrant other_repository_hint answers first and says to choose another name, without the workspace id b-app (read, not run). Existed before branch two-names-hints. Closes when: the search from b/app names the edit in both stores.

## Closed

Fixed in 7d8511963, 6d826fdbe, and b8989ba9c. A sqlite-vec directory outside the checkout has owner records in <dir>/index-owners; a store inside its own checkout has none. A search from b/app returns no file of a/app and names the edit `name = "b-app"`, on sqlite-vec and on Qdrant. Tests: in_a_shared_sqlite_directory_a_member_reads_no_other_index_and_a_worktree_knows_its_id, a_member_with_two_names_is_told_the_edit_and_never_to_choose_a_name.
