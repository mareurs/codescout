---
kind: entry
status: open
title: 'E7c-1 minors: three test and comment gaps, the link argument order, two refusal wordings'
anchors:
- src/librarian/tools/write_guard_tests.rs sha256:01c5fff011022afb41fe88313014df5740624ba366924c8d823b62161f683ef7
- src/librarian/tools/doc_ref.rs sha256:819c4a77566298c56c289d3b0c16adfb47367de9ff598741c2e9522da10b6847
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: low
status_since: 2026-11-26
---

**Summary:** Minor findings of plan E7c-1 (the write gate and the old write arms go), parked at the end of the branch `feat/e7b2-params-refusal-20261125`, merged into `experiments` at `41e15ca02` on 2026-11-27. None changes a result today. Found by the task, whole-branch and fix-wave reviews; the SDD ledger that held them is git-ignored scratch. Line numbers are as the reviewers read them on the branch before the rebase, so re-read before you edit.

**Symptom:**
1. `src/librarian/tools/doc_ref.rs` (the test near line 2543): its mutation note still says "swap the two constants at the `in_main` branch". That branch is now `main_has_the_file`, and the doc comment above the test omits the leg for a stale main row.
2. `src/librarian/tools/write_guard_tests.rs:166-167`: `ALWAYS_REFUSED` exempts `update_entry` only because a comment says it is refused. The pin is `update_entry_is_refused_and_writes_nothing` in `params_refusal_tests.rs`. If `update_entry` writes again, the partition test keeps exempting it. Name that test in the comment, or add one `Artifact.call` leg.
3. `write_guard_tests.rs:255-262`: "changes nothing" checks `docs/plan.md` and `docs/new.md` only, not the catalog or `.codescout/`. That is enough for R1 because the guard runs first, but it is less than the doc comment claims.
4. `link`: its rel-label refusal names the resolved source path, so it runs after the opt-in guard. An agent that passes a bad rel label on a checkout that has not opted in is told to opt in first, then meets the label refusal on the repeat call: one extra turn. Moving the check ahead of the guard changes its text and its order against the shared-source refusal, so the fix wave left it.
5. The by-key rowless refusal still ends "or pass its 16-hex id", which leads to `rowless_refusal`. `ROWS_STOPPED_REMEDY` ("edit the files directly") does nothing for `gather` and `graft`: they are read-set or file actions of E7c-2.
6. `claude-plugins` `codescout-companion/skills/reconnaissance/SKILL.md` line 88 says a recon-box write in a linked worktree without `--project <main>` "is refused", and line 104 tells the agent to commit the printed paths with `git -C <main>`. Rule R5 deleted the box worktree refusal: a box write runs in a linked worktree that has opted in, and its files are in the worktree. Both claims are now wrong there. Reported, not edited: another repository.

**Reproduction:** read the cited lines on `experiments` at `41e15ca02`.

**Root cause:** each item is a gap the reviewers judged below Important; items 4 and 5 are the one-turn cost of a deliberate ordering ruling (the cost is recorded in the ruling, not hidden).

**Evidence:** reviewer reports of the E7c-1 whole-branch review and of the scoped re-review of its fix wave (Opus), 2026-11-26 and 2026-11-27.

**Fix:** fold items 1-3 into the E7c-2 plan's test task; items 4-5 belong to the wording pass E7c-2 does when `move`, `graft`, `rekey_prefix` and `gather` stop asking the opt-in; item 6 is a one-line edit in `claude-plugins`.

## Now

Items 1-3 closed in E7c-2 Task 4 (branch `feat/e7b2-params-refusal-20261125`): the `doc_ref.rs` mutation note and the stale-main-row leg, the `ALWAYS_REFUSED` pointer to `update_entry_is_refused_and_writes_nothing`, and the catalog and `.codescout/` checks of the guarded-writes test. Items 4-6 carried: see the residual `2026-11-27-e7c-2-task-4-residuals-cli-move-rows-a-trivial-door-row-a` (item 5 awaits E7e; item 6 is another repository).
