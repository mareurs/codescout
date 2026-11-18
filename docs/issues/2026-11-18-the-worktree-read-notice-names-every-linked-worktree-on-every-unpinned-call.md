---
id: adb2e505710c09e6
kind: bug
status: open
title: The worktree read notice names every linked worktree on every unpinned call, so run_command results carry about 5 KB of repeated text
tags:
- cluster/unclassified
opened: 2026-11-18
owner: marius
severity: low
---

# BUG: The worktree read notice names every linked worktree on every unpinned call, so run_command results carry about 5 KB of repeated text

## Summary
`worktree_read_notice` (`src/tools/core/types.rs`) lists the absolute path of every linked worktree in its message. A session that has not activated a project receives the notice on every call. For `run_command` it appears twice per result (a `⚠` prefix of `stdout`, plus the `_workspace_notice` field), so a checkout with about 30 linked worktrees adds about 5 KB of identical text to each call.

## Class fit
No class in the roster states a notice whose size grows with the number of worktrees. The closest trait is a hint repeated without new information, but the roster's hint classes are about wrong or missing advice, not about repeated size. This bug is correct text at the wrong volume, so `cluster/unclassified` is the sanctioned place until a class names it.

## Symptom (Effect)
Every `run_command` result in an unpinned session in a checkout with many linked worktrees starts with `⚠ Reads are resolving against "<root>". This repo also has linked git worktrees [<30 paths>] ...` and carries the same text again in `_workspace_notice`. About ten calls cost about 50 KB of context with no new information after the first one. No wrong edit or retry follows, so the severity is low. Filed as an albert-feedback friction, entry `2026-11-18-run-command-repeats-a-2-5-kb-worktree-notice-twice-in-every`.

## Reproduction
1. Open a checkout with many linked worktrees (30 here) and do not call `workspace(action="activate")`.
2. Call `run_command("git rev-parse HEAD")` several times.
3. Each result carries the prefix and the `_workspace_notice` field, each about 2.5 KB. n/n. After a successful `workspace(action="activate", path="<project>")` the notice is gone.

## Environment
codescout 0.15.0, branch `experiments`, Linux.

## Root cause
Three deliberate choices add up. The notice repeats on every unpinned call because a one-shot notice would let a wrong-tree read go unnoticed (`docs/issues/archive/2026-08-15-worktree-guard-covers-writes-but-not-reads.md`). `inject_notice` writes it into both `stdout` and `_workspace_notice` because the sibling field alone was ignored (`docs/issues/archive/2026-08-17-worktree-reads-resolve-against-the-old-project.md`). The message lists every worktree because a test pins that the list is the disclosure half and must survive. Only the third is unbounded: its size is linear in the number of worktrees.

## Evidence
`src/tools/core/types.rs`: `worktree_read_notice` builds `list` from `list_git_worktrees(root)` and joins all of it; `inject_notice` inside `call_content`. Test `worktree_read_notice_activate_remedy_names_the_main_repo_not_a_worktree` in `src/tools/core/tests.rs` pins that the list survives.

## Hypotheses tried
Make the notice one-shot per session: rejected, it reopens the wrong-tree read that the notice exists to stop. Drop the sibling field: rejected, tests and clients read it, and the cost is half of the total.

## Fix
Planned, not done: show at most three worktrees, sorted, and name the rest by number (`and N more; git worktree list names all`). Both the interactive and the peer-serve wording get the cap. The disclosure stays (the caller still sees that other trees exist, which three, and how to list all), the repetition and the two channels stay, and the size becomes constant.

## Tests added
None yet. Planned: a notice for 6 seeded worktrees names exactly three and says `and 3 more`; a notice for 3 or fewer worktrees is byte-identical to today's.

## Workarounds
Call `workspace(action="activate", path="<project root>")` once; the notice stops.

## Resume
Status open. A subagent takes the fix in a worktree; the controller reviews, gates and merges.

## References
- `docs/issues/archive/2026-08-15-worktree-guard-covers-writes-but-not-reads.md`
- `docs/issues/archive/2026-08-17-worktree-reads-resolve-against-the-old-project.md`
- `docs/issues/archive/2026-09-30-the-worktree-read-notice-still-names-list-0-as-the-tree-to-activate.md`
