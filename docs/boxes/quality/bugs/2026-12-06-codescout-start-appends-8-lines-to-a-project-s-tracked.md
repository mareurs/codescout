---
kind: entry
status: open
title: codescout start appends 8 lines to a project's tracked .gitignore; in a Harbor trial the agent spent turns undoing it
created: 2026-12-06
entry_kind: bug
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
severity: medium
status_since: 2026-12-06
---

**What happened:** On 2026-12-06, in a Harbor trial of the code-intel arm (task `agno-agi__agno-8148`, job `smoke-ci-2`, codescout 76794ee76), the first `codescout start` in the task repository appended 8 lines to its tracked `.gitignore`: `.codescout/private-memories/`, `.codescout/usage.db`, `-wal`, `-shm`, `write.lock`, `write.lock.holder`, `checkout.lock`, `checkout.lock.holder`. The agent saw the change and spent two of its 13 calls on it: `git diff .gitignore`, then `git checkout .gitignore`. Reproduced by starting the server in the task image and running `git diff .gitignore`.

**Where:** `MemoryStore::ensure_gitignored` (`src/memory/mod.rs:214`) calls `append_to_root_gitignore` (`src/memory/mod.rs:92`), which writes the root `.gitignore`.

**Why it matters:** a server start in a project that never chose codescout changes a tracked file. The change shows in `git status` and in the agent's patch, and an agent reads it as its own unexplained edit. A patch-based grader would see it.

**Fix direction:** write machine-local ignores to `.git/info/exclude`, git's own place for ignores that are not shared, and keep `.gitignore` for a project that adopts codescout (onboarding). Check the second writer, `ensure_gitignore_lines` (`src/tools/onboarding.rs:1593`), for the same case.

**Evidence:** [[2026-12-06-harbor-smoke-on-swe-rebench-07-2026-the-code-intel-arm-runs]]; trajectory in `/home/marius/work/claude/harbor-eval-data/jobs/smoke-ci-2/`.
