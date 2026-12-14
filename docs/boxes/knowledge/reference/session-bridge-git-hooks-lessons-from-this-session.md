---
kind: entry
status: dropped
title: 'session-bridge git hooks: Lessons from this session'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- I said Albert "did not have" the codescout scripts; git showed they are on his branch. Check git before claiming what a person had.
- A probe copied to the scratchpad breaks sections that resolve sibling paths; change only the one line you mean (`GUARD=` appears 7 times).
- A shell suite with no cargo wrapper is invisible to the gate (`tests/worktree_remove_script.rs` states it).
- `edit_file` on a catalog-managed markdown needs the heading grammar; `create_file` outside the project needs one `@ack_...` approval per directory.
- A fresh claude-plugins worktree lacks `node_modules/ws`: 9 suites fail until `npm ci --offline`. A symlink to main's `node_modules` makes `test-background-wake-package.sh` fail (it wants `ws` inside the root).
- A peer session (codescout-e9) is designing tracker "boxes" (`docs/superpowers/specs/2026-11-17-box-pattern-design.md`); an entry may gain a reserved `log` frontmatter key. It cites the albert-feedback readme. No action unless it lands and touches the lifecycle write path.
- Shared-checkout commit rule: `git add` exact names, `git diff --cached --name-only`, then `git commit -m ... -- <paths>`. To land a worktree branch on the shared `experiments`, rebase it onto `experiments` and run `git merge --ff-only` there: no commit is created, so other sessions' staged paths cannot be swept.

**Part of:** [[session-bridge-git-hooks-generic-core-state-todo-updated]]

## Closed

Archived 2026-12-14 at the operator's word. The work is finished: trailer adoption landed as c998815fb, the claude-plugins side is merged, the operator kept codescout's own pre-push guard (2026-11-17), and the last three commits carry a Session-Id trailer (checked 2026-12-14). The three open questions for the maintainer are filed in runtime/residuals (entry 2026-12-14-session-bridge-git-hooks-three-questions-for-the-maintainer).
