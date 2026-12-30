---
kind: entry
status: open
title: check_garden_is_propose_only test omits -c commit.gpgsign=false and fails under a read-only ~/.gnupg sandbox
claimed_by: 9bb52739
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: wave-6-verify
status_since: 2026-12-30
---

In `src/cli/boxes/check.rs:4247`, `check_garden_is_propose_only_exits_0_and_never_runs_check_py` runs `git -c user.name=t -c user.email=t@example.com commit` without `-c commit.gpgsign=false` (or `GIT_CONFIG_NOSYSTEM=1` / empty `HOME`). When the host user's `~/.gitconfig` sets `commit.gpgsign=true` and the test runs inside a sandbox where `~/.gnupg` is mounted read-only, `gpg` fails to create a lockfile and the test panics.

**Next step:** Pass `-c commit.gpgsign=false` (or isolate git config per `docs/conventions/test-env-isolation.md`) in that test helper.
