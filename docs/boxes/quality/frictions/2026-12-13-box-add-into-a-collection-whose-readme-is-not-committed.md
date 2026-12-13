---
kind: entry
status: inbox
title: box add into a collection whose readme is not committed writes the entry, exits 0, and leaves it uncommitted
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
session: 38ed83f7-5955-40ee-8f5d-796e0e9241e6
severity: low
status_since: 2026-12-13
tool: box
---

On 2026-12-13, right after writing `docs/boxes/context-engineering/claude-patterns/readme.md` (with `commit: new-entries`) and before committing it, `codescout box context-engineering/claude-patterns add …` printed the new key and exited 0. Its stderr said: "not committed: docs/boxes/context-engineering/claude-patterns/readme.md is not committed; commit it first (the commit line of `codescout box new`)", and named the entry file. The entry file stayed on disk, uncommitted.

Cost: the entry missed the auto-commit its readme promises, so it needed a hand commit later; that hand commit (after a directory `git add`) was refused by the shared-index recorder, and took a reset and a re-add by name: three extra calls.

Expected one of: refuse before writing (exit 2, NOT DONE, with the readme commit line to run), or write and print the exact `git add -- <entry> && git commit …` line, as `edit` does. Exit 0 with a file left behind reads as success.


## Evidence (auto)

- row 577762 · call:box knowledge/horizon/add · - · 2026-12-13 09:34:52.878 · exit code 2: the new entry docs/boxes/knowledge/horizon/2026-12-13-a-write-names-the-version-it-read-and-a-stale-write-is.md has the key "2026-12-13-a-write-names-the-version-it-read-and-a-stale-write
