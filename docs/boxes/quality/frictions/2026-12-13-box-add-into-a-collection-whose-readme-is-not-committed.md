---
kind: entry
status: fixed-verified
title: box add into a collection whose readme is not committed writes the entry, exits 0, and leaves it uncommitted
closed: 2026-12-18
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 38ed83f7-5955-40ee-8f5d-796e0e9241e6
severity: low
status_since: 2026-12-18
tool: box
---

On 2026-12-13, right after writing `docs/boxes/context-engineering/claude-patterns/readme.md` (with `commit: new-entries`) and before committing it, `codescout box context-engineering/claude-patterns add …` printed the new key and exited 0. Its stderr said: "not committed: docs/boxes/context-engineering/claude-patterns/readme.md is not committed; commit it first (the commit line of `codescout box new`)", and named the entry file. The entry file stayed on disk, uncommitted.

Cost: the entry missed the auto-commit its readme promises, so it needed a hand commit later; that hand commit (after a directory `git add`) was refused by the shared-index recorder, and took a reset and a re-add by name: three extra calls.

**Fixed 2026-12-17:** branch `fix/friction-wave-4`, commit 15eb151d7, merged into experiments at 5c23c94f8. The refusal names one line that commits the readme with the entries it blocks (`git add -- <readme> <entries> && git commit -m ... -- <readme> <entries>`). The exit code is unchanged (0, the entry is written and stays uncommitted). Test: `the_refusal_for_an_untracked_readme_prints_the_line_that_commits_it_with_the_entry`. Not yet re-measured with scripts/friction-probe.py.

Expected one of: refuse before writing (exit 2, NOT DONE, with the readme commit line to run), or write and print the exact `git add -- <entry> && git commit …` line, as `edit` does. Exit 0 with a file left behind reads as success.


## Evidence (auto)

- row 577762 · call:box knowledge/horizon/add · - · 2026-12-13 09:34:52.878 · exit code 2: the new entry docs/boxes/knowledge/horizon/2026-12-13-a-write-names-the-version-it-read-and-a-stale-write-is.md has the key "2026-12-13-a-write-names-the-version-it-read-and-a-stale-write

## Now

Triage 2026-12-18: fixed in HEAD by 15eb151d7 (reproduced: add prints 'not committed: ... commit it first, with its entries'). Waits on a friction-probe re-measurement for fixed-verified. Side note: that line leaves out an uncommitted box-level readme.

## Closed

Replayed 2026-12-18 on the installed binary in a throwaway repository: `box b/one add` into a collection whose readme was not committed printed `not committed: ... git add -- <readme> <entry> && git commit -m '...' -- <readme> <entry>`. I ran that line as printed: it committed the readme and the entry (2 files changed) with no further refusal.
