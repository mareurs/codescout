---
id: '5aa8fd12265f6a7d'
kind: bug
status: open
title: 'BUG: a glob under `.worktrees` says no files matched, although the same files read by path, and the error does not say the walk skips hidden and git-ignored entries'
tags:
- cluster/selector-narrower-than-its-population
- worktree
- symbols
opened: 2026-11-20
severity: low
unverified: 'The message change has tests and a gate whose default lane was run in a second run (11975 passed, 1 red that passed alone afterwards; its cause not shown by content); the first run of that lane failed on a full RAM-tier slot. Live check 2026-11-21 (private release build of HEAD 182021468, default features, a plain directory with `.wt/src/a.txt` and `vis/b.txt`, tool `symbols`): the glob `.wt/src/*.txt` answered `no files matched glob pattern: .wt/src/*.txt` with the new hint naming `.wt`, and `vis/*.rs` answered the generic hint. That is the message only: the file in `.wt` exists and the walk still does not list it. NOT shown: which of hidden(true) and git_ignore(true) excludes .worktrees (both apply); the walk still skips the directory; the hint is not given for a hidden directory behind a wildcard or a git-ignored visible one; a live run inside a real `.worktrees` directory.'
---

# BUG: a glob under `.worktrees` says no files matched, although the same files read by path, and the error does not say the walk skips hidden and git-ignored entries

## Summary

`symbols(path="<glob>")` expands a glob with `resolve_glob_for`, which walks the project root with `ignore::WalkBuilder::hidden(true).git_ignore(true)`. A linked worktree under `.worktrees/` is a hidden directory and is listed in `.gitignore`, so a glob into it matches nothing. The error, `no files matched glob pattern: …`, hints "Try a broader pattern or use tree to verify the path exists" and does not say that hidden and git-ignored entries were not walked. The same files read by an explicit path.

## Class fit

The trait shown is a selector that is narrower than the population it seems to cover: the glob walk silently leaves out a whole class of entries, and the zero it returns reads as "no such files". It differs from the class's other members in that the same files are reachable by a plain path in the same tool, so the caller can be told the exact reason and the exact way around it.

## Symptom (Effect)

On 2026-11-20, with the worktree `.worktrees/memory-intent-fixes-20261120` present:

- `symbols(path=".worktrees/memory-intent-fixes-20261120/src/util/*.rs")` fails with `no files matched glob pattern: .worktrees/memory-intent-fixes-20261120/src/util/*.rs` and the hint above.
- `symbols(depth=0, path=".worktrees/memory-intent-fixes-20261120/src/util/path_security.rs")` returns the file's symbols (105).

## Reproduction

1. Have a linked worktree under `<project>/.worktrees/<name>`.
2. Call `symbols` with a glob path that points into it, then with one file of it.

## Environment

Linux, `experiments` at `8c7614f3f`, project `codescout`, `.gitignore` line 215 is `.worktrees/`.

## Root cause

`resolve_glob_for` (`src/fs/mod.rs`) builds `ignore::WalkBuilder::new(&root).hidden(true).git_ignore(true)` and matches each walked path against the glob. `.worktrees` is excluded by `hidden(true)` (a dot directory) and by `git_ignore(true)` (`git check-ignore -v` names `.gitignore:215:.worktrees/`); either alone is enough, and I did not separate them. When nothing matches it returns the `RecoverableError` quoted above. The non-glob branch of the same function does not walk, so a single path works.

## Evidence

The two calls above, run in one session, and the code of `resolve_glob_for` read on 2026-11-20. `git check-ignore -v` on a file of that worktree printed `.gitignore:215:.worktrees/`.

## Hypotheses tried

None beyond the two filters; which of them matters was not tested.

## Fix

Partly made, in `e0f757e1f` (`experiments`), 2026-11-20: the zero now says why. `hidden_directory_in_glob_prefix` (`src/fs/mod.rs`) finds the first hidden (dot) directory in the literal prefix of the glob, before its first wildcard (`.wt` for `.wt/src/*.rs`), and then the hint of `no files matched glob pattern` reads: "The glob walk skips hidden (dot) directories and git-ignored entries, and `<dir>` is hidden: its files read by their own path, or list them with tree." Any other glob keeps the generic hint. The walk itself is NOT changed: a glob into `.worktrees` still matches nothing.

Limits: a hidden directory behind a wildcard (`**/.wt/x.rs`) is not found and keeps the generic hint; an entry that is git-ignored but not hidden is named in the sentence but not detected, so the generic hint stays for it.

Not done, a decision for the owner: let a glob whose literal prefix names a hidden directory walk that directory. If that is done, the glob branch of `list_overview` must first pick its language server with `lsp_root_for` per file, because it uses the project root today (`client_within_budget(…, &root, …)`), and the routing fix `64105b3e1` left it out.

## Tests added

- `fs::tests::a_glob_into_a_hidden_directory_says_the_walk_skips_it`: red on the old code (the hint was the generic text), green after.
- `fs::tests::a_glob_with_no_match_in_a_visible_directory_does_not_blame_hidden_entries`: a guard, green before and after.
- Gate of 2026-11-20: format, clippy, the lean lane (11878) and Python (2056) green in the first run; its default lane could not run (ENOSPC in the full RAM-tier slot, not the code), so it ran again on a disk slot: 11975 passed and 1 failed, `tools::run_command::attribution::tests::embedded_scripts_are_the_repo_copies`, which passed when run alone on the current sources (the file `scripts/write_targets.py` was rewritten on disk during that run; the cause was not compared by content); the doc tests passed.
- Live check 2026-11-21 with a private release build of HEAD `182021468` (build removed afterwards): through the MCP server over stdio, `symbols` with the glob `.wt/src/*.txt` in a plain directory returned the zero error with the hint "The glob walk skips hidden (dot) directories and git-ignored entries, and `.wt` is hidden: …"; `vis/*.rs` returned the generic hint. The file `.wt/src/a.txt` existed, so the zero is the walk, as the bug says.

## Workarounds

Pass the file path, or list the directory with `tree` and read each file by path.

## Resume

Decide whether the glob walk should enter a hidden directory named by the glob's own prefix; if so, route the glob branch of `list_overview` through `lsp_root_for` per file first. Until then the zero is explained and the cause stays, so the status stays open.

## References

- `src/fs/mod.rs` `resolve_glob_for`; `src/tools/symbol/list_overview.rs` glob branch (`client_within_budget(…, &root, …)`).
- `docs/adrs/2026-08-27-negative-results-name-their-scope.md`; bug `1e05f4a3bb804f98` and the worktree-routing fix `64105b3e1`, which left this branch out.
