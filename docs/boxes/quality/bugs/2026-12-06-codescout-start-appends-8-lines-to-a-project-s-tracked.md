---
kind: entry
status: fixed
title: codescout start appends 8 lines to a project's tracked .gitignore; in a Harbor trial the agent spent turns undoing it
closed: 2026-12-06
created: 2026-12-06
entry_kind: bug
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-06 open -> fixed codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
severity: medium
status_since: 2026-12-06
---

**What happened:** On 2026-12-06, in a Harbor trial of the code-intel arm (task `agno-agi__agno-8148`, job `smoke-ci-2`, codescout 76794ee76), the first `codescout start` in the task repository appended 8 lines to its tracked `.gitignore`: `.codescout/private-memories/`, `.codescout/usage.db`, `-wal`, `-shm`, `write.lock`, `write.lock.holder`, `checkout.lock`, `checkout.lock.holder`. The agent saw the change and spent two of its 13 calls on it: `git diff .gitignore`, then `git checkout .gitignore`. Reproduced by starting the server in the task image and running `git diff .gitignore`.

**Where:** `MemoryStore::ensure_gitignored` (`src/memory/mod.rs:214`) calls `append_to_root_gitignore` (`src/memory/mod.rs:92`), which writes the root `.gitignore`.

**Why it matters:** a server start in a project that never chose codescout changes a tracked file. The change shows in `git status` and in the agent's patch, and an agent reads it as its own unexplained edit. A patch-based grader would see it.

**Fix direction:** write machine-local ignores to `.git/info/exclude`, git's own place for ignores that are not shared, and keep `.gitignore` for a project that adopts codescout (onboarding). Check the second writer, `ensure_gitignore_lines` (`src/tools/onboarding.rs:1593`), for the same case.

**Evidence:** [[2026-12-06-harbor-smoke-on-swe-rebench-07-2026-the-code-intel-arm-runs]]; trajectory in `/home/marius/work/claude/harbor-eval-data/jobs/smoke-ci-2/`.

## Closed

Fixed in `792a4b672` (patch-id `02eadea0fc83`) on `experiments`:
- `MemoryStore::ensure_gitignored` (`src/memory/mod.rs`) now discovers the enclosing repository via `git2::Repository::discover` and writes the 8 activation ignore lines to `<commondir>/info/exclude` (matching `git rev-parse --git-path info/exclude`), leaving root `.gitignore` untouched (and writing nothing outside a git repository).
- Linked worktrees resolve to the shared main repository's `<commondir>/info/exclude`; sub-projects below the repo workdir prefix each entry with the workdir-relative path; symlinked `commondir`/`info`/`exclude`, non-regular files, and read-only `.git` mounts degrade gracefully to self-ignoring directories (`ignore_from_inside`) without failing activation.
- Verified the second writer, `ensure_gitignore_lines` (`src/tools/onboarding.rs:1571`), is reachable only from explicit `onboarding` (`perform_full_onboarding`), never from `codescout start`, and intentionally keeps writing root `.gitignore` because `derived::guard::opted_in` requires `/.codescout/derived.db*` in the committed root `.gitignore`.
- Verified with `cargo test --lib` (`251 passed; 0 failed`, covering normal repos, linked worktrees, sub-projects, non-git dirs, read-only `.git/info`, symlink safety, `Agent::new`, `onboarding`, and `grep`), `cargo test --test memory_write_history` (`16 passed; 0 failed`), `rustfmt --edition 2021 --check`, `cargo clippy --lib --tests -- -D warnings`, and `cargo clippy --no-default-features --lib -- -D warnings`.
