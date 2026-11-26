---
kind: entry
status: inbox
title: a peer's box add commit swept my staged file into its commit
tags:
- shared-checkout
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:a5f8cd5e-dfe7-4626-ba3f-9266eec239a6'
session: a5f8cd5e-dfe7-4626-ba3f-9266eec239a6
severity: low
status_since: 2026-11-26
tool: box add
---

I staged src/tools/semantic/semantic_search.rs with git add, read the staged diff, and ran git commit by pathspec in a separate call about a minute later. Another session's box add commit, b021ad53c (docs(trackers): open-issue-work-queue: add filed 1 entry, trailer Codescout-Box-Run), had already taken my 21 staged lines. My own git commit then found nothing to commit and printed no error. Expected: the foreign-index guard (refuse an index commit carrying another session's staged paths) stops a commit that carries a path another session staged; here the box add commit took it with no refusal. Evidence: git show --stat b021ad53c lists only src/tools/semantic/semantic_search.rs, 21 insertions, none of the box entry's own file. Cause not examined: I did not read how the box add commit stages.
