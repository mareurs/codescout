---
kind: entry
status: dropped
title: '`/code-review` given a PR number reviewed the local working tree instead'
closed: 2026-12-17
created: 2026-09-15
entry_kind: friction
log:
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-3 — `/code-review` given a PR number reviewed the local working tree instead

**Valid:** dated 2026-09-15

**Observed:** 2026-09-15, invoked `/code-review` with args `20 high` to review pull request #20. The skill reported its own scope as `git diff @{upstream}...HEAD` (14 commits) + `git diff HEAD` + untracked files — i.e. the LOCAL branch and peers' uncommitted work — not the pull request. Its 14 findings were in `src/tools/output_buffer.rs`, `src/tools/run_command/*`, `scripts/pre-push-foreign-session-guard.sh` and an untracked `AGENTS.md`. PR #20 touches **none** of those files; it is entirely under `src/librarian/`.

**Impact:** the pass consumed 203k subagent tokens / 35 tool calls / 618s and returned **zero** findings about the target. That is worse than an empty result, because the findings are *real defects in other sessions' in-flight code* — so the output reads as a substantive review and invites editing a peer's uncommitted Rust, which this repo files as its own defect (`docs/issues/archive/2026-09-03-the-gates-first-step-reformats-every-peers-uncommitted-rust.md`).

**Cost had it been trusted:** PR #20 carried a load-bearing defect — `std::fs::copy` of a WAL-mode catalog as the sole backup before a destructive vector rebuild, measured at 51 committed rows live / 1 in the copy. A reviewer reporting "review found nothing in the PR" on the strength of this pass would have merged it unreviewed. It was caught by a manual read running in parallel, not by the skill.

**Why it is hard to notice:** the skill *does* print its scope, but as a statement of fact rather than as an echo of the argument it was given. A caller who passes `20` and reads back `@{upstream}...HEAD` must spot that the two disagree; nothing errors, and a PR number is not rejected as unsupported. Same shape as this corpus's recurring *plausible answer rather than an error*.

**Status:** open. `/code-review` is a Claude Code built-in, not a project surface, so the repair is upstream and not ours to make. Recorded here so the next session reviewing a PR does not spend a full pass rediscovering it — and, if using it on a PR, reads the findings' file paths against the PR's own file list before drawing any conclusion.

**Index row:** | F-3 | 2026-09-15 | high | tooling | open | `/code-review` given a PR number reviewed the local working tree instead, returning 14 findings about peers' uncommitted code and none about the PR |

## Closed

Swept 2026-12-17 (D16). The /code-review skill now accepts a PR number, branch or path target. Behaviour not run.
