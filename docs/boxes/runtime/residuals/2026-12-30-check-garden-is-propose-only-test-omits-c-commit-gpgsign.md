---
kind: entry
status: done
title: check_garden_is_propose_only test omits -c commit.gpgsign=false and fails under a read-only ~/.gnupg sandbox
closed: 2026-12-30
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:39a178c4-a5d7-4638-9de0-0b2fffe5687f'
- '2026-12-30 edited:claimed_by codescout:39a178c4-a5d7-4638-9de0-0b2fffe5687f'
source: wave-6-verify
status_since: 2026-12-30
---

In `src/cli/boxes/check.rs:4247`, `check_garden_is_propose_only_exits_0_and_never_runs_check_py` runs `git -c user.name=t -c user.email=t@example.com commit` without `-c commit.gpgsign=false` (or `GIT_CONFIG_NOSYSTEM=1` / empty `HOME`). When the host user's `~/.gitconfig` sets `commit.gpgsign=true` and the test runs inside a sandbox where `~/.gnupg` is mounted read-only, `gpg` fails to create a lockfile and the test panics.

**Next step:** Pass `-c commit.gpgsign=false` (or isolate git config per `docs/conventions/test-env-isolation.md`) in that test helper.

## Closed

Fixed in `c31675e34`. With `commit.gpgsign=true` and a read-only `GNUPGHOME`, 112 tests of `cli::boxes` failed in git helpers that signed (`check.rs`, `scratch.rs`, `mv.rs`, `read.rs`, `mod.rs`); under the same config 2013 pass now. Test: `the_garden_fixture_commits_on_a_host_that_signs_and_cannot`; its mutation is killed.
