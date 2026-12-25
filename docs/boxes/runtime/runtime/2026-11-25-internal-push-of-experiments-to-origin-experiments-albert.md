---
kind: entry
status: done
title: 'Internal push of experiments to origin/experiments-albert: the steps that worked on 2026-11-24'
closed: 2026-12-25
created: 2026-11-25
entry_kind: note
log:
- '2026-11-25 open created codescout:ce0a6936-5650-4ce2-bd20-10d01f955692'
- '2026-12-25 open -> done codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
status_since: 2026-12-25
topics:
- albert-push
- pre-push-guard
---

`origin/experiments-albert` is an internal branch for one external user. No peer needs a notice for it. The first push (fast-forward `afac1bb72` to `b2353f238`, 2205 commits from other sessions) went like this. The general rules are in `docs/conventions/shared-checkout-commit-sequence.md`.

1. **Pin the tip.** `git rev-parse experiments` once, write the SHA down, and use only that SHA. The shared checkout moves while you work.
2. **Check the range.** `git fetch origin`, then `git merge-base --is-ancestor origin/experiments-albert <sha>` must succeed. A fast-forward needs no force.
3. **Push by refspec of the SHA**, not by branch name: `git push origin <sha>:refs/heads/experiments-albert`. A SHA refspec runs the pre-push guard like any other push.
4. **The guard refuses a range with commits of foreign sessions.** Read its banner. Only the operator may ack: `CODESCOUT_PUSH_ACK="<sid>,<sid>,…"`, with the ids copied verbatim from the banner. Never take them from `list_sessions`, and never type `all` (a hold refuses before the ack is read).
5. **Gate.** The operator may waive the full gate for an internal branch. Say in the final report that the pushed tip has no green gate. For a green tip: `scripts/gate.sh --check` in a clean worktree of that SHA, then `scripts/worktree-remove.sh`.
6. **Verify.** `git ls-remote origin refs/heads/experiments-albert` must print the pinned SHA.

Measured on 2026-11-24: the push needed the operator's ack of the sessions listed in the banner. The operator said not to notify those sessions, because the branch is internal.

## Closed

The operator had origin/experiments-albert deleted on 2026-12-25 (last tip d1ecb398c, all of it on origin/experiments-micurs). Do not push it again. The same steps hold for `experiments-micurs`.
