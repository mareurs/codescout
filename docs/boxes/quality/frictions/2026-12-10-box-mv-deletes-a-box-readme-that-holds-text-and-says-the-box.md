---
kind: entry
status: inbox
title: box mv deletes a box readme that holds text and says the box holds nothing else
created: 2026-12-10
entry_kind: friction
friction_kind: other
log:
- '2026-12-10 inbox created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
session: 97821387-518c-4fff-b9c7-a07bac4fa3ef
severity: low
status_since: 2026-12-10
tool: codescout box mv
---

**What happened:** `codescout box mv` removes the box readme of a box that loses its last collection and prints `box <path>/readme.md: removed, the box holds nothing else`. Four box readmes held prose, not just a title: MRV-poc `retrieval-lanes/readme.md` (2022 bytes, "What each lane takes", cited by a memory), `golden-dataset` (266 bytes), `research` (226 bytes), and claude-plugins `codemode` (495 bytes). Stub readmes are 36 to 64 bytes. The text stays in git history only.

**What I did:** found it by checking the sizes of every deleted box readme with `git show <commit>^:<path> | wc -c` after the moves. The MRV-poc branch `box-default-layout` carries the deletions; nothing is restored yet.

**Worth keeping:** a box readme above a stub size should not be removed without a word. `box mv` could refuse, keep the file, or print the text it drops, and the dry run should say it before `--apply`.
