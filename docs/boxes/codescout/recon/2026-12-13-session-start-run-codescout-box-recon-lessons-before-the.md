---
kind: entry
status: done
title: 'session-start: run codescout box recon lessons before the first commit or the first verdict of a session, not only before a dispatch'
closed: 2026-12-24
created: 2026-12-13
entry_kind: lesson
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**Rule:** run `codescout box recon lessons` once, early: before the first commit of the session and before the first "exists / missing" verdict that will be written into a box, a plan or a doc. Do not wait for a dispatch or a shape-changing edit to trigger recon.

**Applies when:** a session commits, or files a finding about what the code does or lacks, before it has run reconnaissance.

**Because:** [[2026-12-13-context-engineering-staged-a-new-collection-by-directory-and]] and [[2026-12-13-context-engineering-the-missing-verdict-for-version-on-write]]. In one session two open lessons ([[2026-12-06-carbon-migration-commit-a-staged-rename-by-naming-both-paths]], [[2026-12-06-carbon-migration-before-deciding-to-build-a-feature-search]]) would each have prevented a mistake, and neither was read, because the lessons list is printed only when recon runs, and recon ran last.

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-before-you-write-that-codescout-lacks-something-search-for]]
