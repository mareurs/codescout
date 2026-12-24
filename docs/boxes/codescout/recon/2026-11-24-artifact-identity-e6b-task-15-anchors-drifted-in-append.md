---
kind: entry
status: done
title: 'artifact-identity-e6b: Task 15 anchors drifted in append_entry.rs and the companion skills'
closed: 2026-12-24
created: 2026-11-24
entry_kind: friction
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** Plan E6 Task 15 (docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md:404-405) cites `append_entry.rs` `mod taxonomy_recipes` "doc :3353 names refuse_undeclared_prefix; a test asserts the mirrored texts :3374, :3389 equal refuse_undeclared_prefix's messages". In the post-merge tree the module starts at :3164; the doc of `check_prose` (:3439-3440) says it "Mirrors `allocate_entry_id`, the only reader of the declaration" (false: `entry_alloc::allocate`, entry_alloc.rs:66, reads it too); the test `prose_check_mirrors_both_allocator_refusals` (:4024) asserts with `contains`, not equality. In claude-plugins, `reconnaissance/SKILL.md:101` holds no reservation sentence (recon moved to the recon box), `references/append-entry-anchoring.md` no longer exists, and the template's line is :82, not :84. tracker-hygiene :103/:197 and spec-drift :71 match.

**What I did:** The Task 15 dispatch carries the real anchors and drops the gone files from the list.

**Worth keeping:** a plan written before a merge of a peer's refactor needs its line anchors re-read after the merge, file by file, including files in a sibling repository.

## Closed

The work it describes has ended. Line anchors of the E6 Task 15 plan; the plan has landed. (src/librarian/catalog/ no longer exists (e6b8d3df1))
