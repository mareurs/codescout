---
kind: entry
status: landed
title: A review base recorded before dispatch silently widened to three peers' commits — and one git identity means `%an` cannot separate them
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-23 open -> landed codescout:168eeee2-0dad-42e3-b499-e332aecc7bf6'
severity: high
status_since: 2026-12-23
---

## F-47 — A review base recorded before dispatch silently widened to three peers' commits — and one git identity means `%an` cannot separate them

**Valid:** conditional — `superpowers:subagent-driven-development` derives a task's review base from the task's own commits rather than from a HEAD recorded before dispatch

**Severity:** high — would have spent an Opus review seat on three other sessions' diffs and returned Important findings against work the task never touched, which I would then have routed into a fix loop aimed at the wrong implementer.

**Status:** landed — claude-plugins `a9d72529` adds the rule to `codescout-companion:reconnaissance`: a review takes its base from the commits of the dispatch, `<first>^ <last>`, and replaces the recorded `BASE` of the SDD skill. Claude Code loads this plugin from its local checkout, so a session that starts after that commit reads the rule; Codex gets it with the next companion release. The text of `superpowers:subagent-driven-development` is unchanged.

**Observed:** The SDD skill prescribes recording `BASE = git rev-parse HEAD` *before* dispatching an implementer, and warns explicitly against `HEAD~1` because it "silently drops all but the last commit of a multi-commit task". Both halves are correct — and on a shared checkout the guard **inverts**.

Three peer sessions committed into `experiments` while my Task 1 ran. `review-package … e20b794f e701ec59` therefore produced **4 commits, 119,298 bytes** — `a24c93a7`, `781633e4` and `655c0b6f` are other sessions' work. Re-scoped to the commit's true parent, `781633e4..e701ec59`: **1 commit, 15,523 bytes.**

**Why the usual disambiguator is dead here.** Every commit in this repo is authored `Marius Ailinca` — one git identity across every concurrent session — so `%an` separates nothing inside a range. The `Session-Id:` trailer is the only positive discriminator, and it is per-commit rather than per-range, so it cannot be used to *scope* a range, only to audit one afterwards.

**Why it is silent.** The widened range is a valid range; the diff is well-formed; the reviewer reads it and produces findings. Nothing errors. The only tell was the script's own `4 commit(s)` line in its success message — a number printed beside a path, in a step whose purpose is generating a file. Had the task been multi-commit I would have had no cheap tell at all, because "more than one commit" is then the expected state.

**The class.** *A correct method whose precondition the environment withdraws.* "Record BASE before dispatch" is correct exactly when the branch advances only through the controller — which the method never states, because on a single-session checkout it cannot be false. `codescout-ca` observed the same shape in a different subsystem the same night (a prescribed ledger remedy whose second half lived in a file frozen by another session's uncommitted work), which is what suggests it is a class rather than a one-off.

**Remedy, and why it is strictly better rather than a trade.** Derive the base from the task's own first commit after the fact — `<first-task-sha>^` — never from HEAD before dispatch. It is correct on a single-session checkout too, where it is identical to the recorded BASE, so there is no world in which the pre-recorded value is the better input. The skill's warning against `HEAD~1` still stands and is unaffected: `HEAD~1` is wrong because it is anchored to the range's *end*; this is anchored to its *start*.

**What this does not claim.** I have not checked whether the other `scripts/` in that skill share the assumption, and I have not re-derived the peer's cross-subsystem instance myself — it is reported here as their observation, not my measurement.

**Index row:** | F-47 | A review base recorded before dispatch silently widened to three peers' commits — one git identity means `%an` cannot separate them | open |

## Now

Re-checked 2026-12-17 in superpowers 7.1.0 (newest cached): `subagent-driven-development/SKILL.md` line 204 still says "Record BASE (`git rev-parse HEAD`) before dispatching", and lines 248 and 273 still pass that BASE to `scripts/review-package`. No text mentions a shared checkout. The condition of this entry is not met, so the entry stays valid. The skill belongs to the superpowers marketplace, not to this repository.

Measured 2026-12-26 in the Claude Code transcripts since 2026-12-23 12:00: 39 `review-package` calls, 37 of them by one session. That session had loaded the reconnaissance skill with the rule 5 times, and no call used a `<first>^` base: 38 gave a recorded SHA and one a merge base. No range was seen to widen: the 16 ranges with two SHAs that could be read back hold only commits of their own work. So the rule is delivered and not followed, and nothing in this period tested it on a branch that other sessions commit to. The entry stays landed.

Added 2026-12-26, claude-plugins `4a036c63` (merged locally as `3bedf7de`, not pushed): after `review-package`, the Claude Code mod of codescout-companion names the commits of other sessions in the package, by their `Session-Id` trailer, and says how to package only the own ones. It blocks nothing. Replayed on the packages in the transcripts whose commits still exist: 19 of 349 get the line, and the ranges of F-47 and F-48 are among them. A live `claude -p` session got it through native Bash and through `run_command`. It is silent in Codex and in a repository whose commits carry no trailer (this repository writes it). Not known yet: whether an agent that gets the line packages the range again. Close when a session in real use got it and acted on it.

**Promoted from:** [[2026-09-02-a-review-base-recorded-before-dispatch-silently-widened-to]]
