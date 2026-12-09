---
kind: entry
status: open
title: 'carbon-migration: commit a staged rename by naming both paths, and stage every path by name'
created: 2026-12-06
entry_kind: lesson
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
status_since: 2026-12-06
---

**Rule:** When a commit carries a `git mv`, put both the old and the new path in the commit pathspec; never build the pathspec from `git diff --cached --name-only`, which names a rename by its new path only. Stage each path by name (`git add -- <file>`), never by directory: the shared-checkout recorder attributes only named paths, so a directory add makes your own files read as a peer's.

**Applies when:** committing a module move or any change that renames a file in this shared checkout.

**Because:** step 2 of the leaf-module moves on 2026-12-06. A directory `git add` made the guard refuse 7 of my own files as "theirs", and the next pathspec, taken from `--name-only`, left the staged deletion of `src/tools/markdown/frontmatter.rs` out of `5922ec9ce`, so HEAD held both copies until `95f5c15de`. [[2026-12-05-move-the-misplaced-concepts-to-leaf-modules-inside-the-one]]
