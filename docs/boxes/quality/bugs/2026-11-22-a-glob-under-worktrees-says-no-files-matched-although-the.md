---
kind: entry
status: fixed
title: a glob under `.worktrees` says no files matched, although the same files read by path, and the error does not say the walk skips hidden and git-ignored entries
closed: 2026-12-11
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 landed -> fixed codescout:anonymous'
- '2026-12-11 edited:unverified codescout:anonymous'
severity: low
status_since: 2026-12-11
unverified: RESOLVED — Reproduced through MCP in a registered Git worktree under a hidden and ignored parent. The fixed build passed the explicit overview and name search, broad-glob and scoped-zero cases. The full development gate passed.
---

## Summary

`symbols(path="<glob>")` expands a glob with `resolve_glob_for`, which walks the project root with `ignore::WalkBuilder::hidden(true).git_ignore(true)`. A linked worktree under `.worktrees/` is a hidden directory and is listed in `.gitignore`, so a glob into it matches nothing. The error, `no files matched glob pattern: …`, hints "Try a broader pattern or use tree to verify the path exists" and does not say that hidden and git-ignored entries were not walked. The same files read by an explicit path.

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

Partly made, in `e0f757e1f` (`experiments`), 2026-11-20: the zero now says why. `hidden_directory_in_glob_prefix` (`src/fs/mod.rs`) finds the first hidden (dot) directory in the literal prefix of the glob, before its first wildcard (`.wt` for `.wt/src/*.rs`), and then the hint of `no files matched glob pattern` reads: "The glob walk skips hidden (dot) directories and git-ignored entries, and `<dir>` is hidden: its files read by their own path, or list them with tree." Any other glob keeps the generic hint. That first fix gave a diagnosis for the original walk and its exclusions.

The glob walk now starts in a registered linked worktree under the project when the literal directory prefix names that worktree under a hidden path. Globs still match project-relative paths and respect the worktree's own ignore rules. A wildcard in place of the worktree name follows the main walk's hidden-directory rules. Overview and name search both route matching files to the worktree's language server.

Reproduced over MCP on 2026-12-11. The named glob previously failed while the exact file path returned its symbol. In the repaired run, both the overview and name search found a symbol in a file created only in the worktree. The project-wide glob stayed in main, an ignored file stayed excluded, and the zero-result message named the worktree that was searched. All 12 targeted tests and `./scripts/gate.sh --check` passed.

## Tests added

- `fs::tests::a_glob_into_a_hidden_directory_says_the_walk_skips_it`: red on the old code (the hint was the generic text), green after.
- `fs::tests::a_glob_with_no_match_in_a_visible_directory_does_not_blame_hidden_entries`: a guard, green before and after.
- Gate of 2026-11-20: format, clippy, the lean lane (11878) and Python (2056) green in the first run; its default lane could not run (ENOSPC in the full RAM-tier slot, not the code), so it ran again on a disk slot: 11975 passed and 1 failed, `tools::run_command::attribution::tests::embedded_scripts_are_the_repo_copies`, which passed when run alone on the current sources (the file `bundled/write_targets.py` was rewritten on disk during that run; the cause was not compared by content); the doc tests passed.
- Live check 2026-11-21 with a private release build of HEAD `182021468` (build removed afterwards): through the MCP server over stdio, `symbols` with the glob `.wt/src/*.txt` in a plain directory returned the zero error with the hint "The glob walk skips hidden (dot) directories and git-ignored entries, and `.wt` is hidden: …"; `vis/*.rs` returned the generic hint. The file `.wt/src/a.txt` existed, so the zero is the walk, as the bug says.

## Workarounds

Pass the file path, or list the directory with `tree` and read each file by path.

## Resume

Verified with a named linked worktree, a project-wide glob, and a named glob with no hits.

## References

- `src/fs/mod.rs` `resolve_glob_for`; `src/tools/symbol/list_overview.rs` glob branch (`client_within_budget(…, &root, …)`).
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`; bug `1e05f4a3bb804f98` and the worktree-routing fix `64105b3e1`, which left this branch out.

## Fix provenance

- **SHA:** `e0f757e1fe52503902d032ee0c302175001ee001` (`experiments`)
- **patch-id:** `ebc87b313ec35321e6fd1f39139a262bd32d7567`
- **SHA:** `cec3a83aaf58058f3b13945a6bf72902bd4ea7b9` (`experiments`)
- **patch-id:** `feceac016e98a4444b8d96cff12c9070efedb2d5`

## Closed

A real Git worktree replay confirmed that an explicit glob finds its symbols and that a broad glob stays in the main checkout. The routing regression and full development gate passed.
