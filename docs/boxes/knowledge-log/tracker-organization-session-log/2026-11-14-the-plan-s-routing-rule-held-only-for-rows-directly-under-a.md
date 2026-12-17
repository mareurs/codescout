---
kind: entry
status: done
title: 'The plan''s routing rule held only for rows directly under a managed root: a nested-worktree entry skipped the lifecycle route'
closed: 2026-12-17
created: 2026-11-14
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-5 — The plan's routing rule held only for rows directly under a managed root: a nested-worktree entry skipped the lifecycle route

**Valid:** dated 2026-11-14

**Observed:** The plan's routing rule was "doc(update) routes by `layout::place(rel_path)` giving `Role::Entry`". The implementation derived `rel_path` from a catalog row's `abs_path` and the first containing managed root, `managed_roots` lists the session's git root first. For a row in a nested worktree (`<main>/.worktrees/x/docs/trackers/<collection>/<entry>.md`; this repo nests its worktrees under `.worktrees/`) the relative path became `.worktrees/x/docs/trackers/...`. `place` needs the path to start with `docs/trackers/`, so it returned None and the generic path ran, which wrote an undeclared status with no `status_since`. The write door did not stop it: `door_root` narrows to the nearest `.git`, and a worktree's `.git` file counts. The Task 9 review found the Windows spelling form of this class (`//?/C:/..` against `\\?\C:\..`) and fixed that one. Task 10 reused the helper. The whole-branch review found the nested-worktree form.

**Expected:** that a lifecycle-looking file always takes the lifecycle route or is refused loudly (the Task 9 ruling against silent fallback).

**Cost:** no data lost, and no worse than before the branch. It would have become live when Plan D creates entries in worktrees. The fix (`5bfeeee11`) narrows the root with `util::door_root` when the first root does not place but a nearer repository does. Two limits remain: a lifecycle-looking path with no `.git` between the root and the file still takes the generic path, and on Windows the narrowing probably does not apply (same spelling problem; unverified, no test).

**Rests on:** the final review report ([[test-escape-hardening:I-1]]), the re-review report (F2 verdict and Minor 3), `src/librarian/tools/mod.rs` `root_and_rel_path` and `util.rs` `door_root`, read on 2026-11-14.

**Fix:** done for the Unix case. The Windows case is parked in the parked-items memory `tracker-lifecycle-parked-items` (§ Parked from tools part 1).

**Index row:** | F-5 | 2026-11-14 | med | stale-claim | mitigated | **The routing rule "place(rel_path) gives Role::Entry" held only for rows directly under a managed root** — a nested-worktree row skipped the lifecycle route silently; fixed for Unix, Windows parked |

## Closed

Swept 2026-12-17 (D16). src/librarian/tools/mod.rs:468-480 narrows the root with door_root (5bfeeee11). The Windows remainder is the open bug 2026-11-22-the-nested-worktree-routing-fix-for-entry-update-and-readme.
