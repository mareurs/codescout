---
kind: entry
status: landed
title: F-47's remedy names the unit "task", but the thing that needs a base is the DISPATCH — so a fix round re-uses the implementation commit and widens 14×
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-23 open -> landed codescout:168eeee2-0dad-42e3-b499-e332aecc7bf6'
severity: high
status_since: 2026-12-23
---

## F-48 — F-47's remedy names the unit "task", but the thing that needs a base is the DISPATCH — so a fix round re-uses the implementation commit and widens 14×

**Valid:** conditional — an SDD review package's base is expressed relatively (`<sha>^..<sha>`, or `git show <sha>`) rather than as a literal SHA pair

**Severity:** high — the same counterfactual as `prompt-surface-measurement-session-log:F-47`, deliberately rated the same: an Opus review seat spent on ten other commits, returning Important findings against work the dispatch never touched, which the controller then routes into a fix loop aimed at the wrong author.

**Status:** landed — claude-plugins `a9d72529` adds the rule to `codescout-companion:reconnaissance`: a review takes its base from the commits of the dispatch, `<first>^ <last>`, and replaces the recorded `BASE` of the SDD skill. Claude Code loads this plugin from its local checkout, so a session that starts after that commit reads the rule; Codex gets it with the next companion release. The text of `superpowers:subagent-driven-development` is unchanged.

**Observed:** `prompt-surface-measurement-session-log:F-47`'s remedy reads *"derive the base from the task's own first commit after the fact — `<first-task-sha>^`"*. I wrote that remedy into Plan 2's stop-and-resume note as the range `cb6aed69..aab0c4ef`, annotated *"that range is the fix commit's true parent → head"*, and cited [[knowledge-log-prompt-surface-measurement-session-log:F-47]] in the same sentence as the reason. **The annotation is false.** `aab0c4ef`'s parent is `dde26886`; `cb6aed69` is Plan 2's *implementation* commit, ten commits earlier.

Measured 2026-09-02, building the package the note prescribed:

| package | bytes | files |
|---|---|---|
| `git show aab0c4ef` (correct) | 10,674 | 3 — `src/engines/{coordinator,emitters,mod}.rs` |
| `git diff cb6aed69 aab0c4ef` (as noted) | 148,930 | 20 |

A factor of **14**, with 17 of the 20 files belonging to other work — four peer commits plus six of my own docs commits, all landed in the ~35 minutes between the two.

**Why [[knowledge-log-prompt-surface-measurement-session-log:F-47]]'s own remedy did not prevent this.** [[knowledge-log-prompt-surface-measurement-session-log:F-47]] quantifies over *tasks*, and a task has more than one dispatch: implementation, then one fix round per review cycle, each producing a commit and each earning its own review. The unit that needs a base is the **dispatch**, not the task. Applied to a fix round, *"the task's first commit"* resolves to the implementation commit — the wrong end of the range, and wrong in precisely the direction [[knowledge-log-prompt-surface-measurement-session-log:F-47]] exists to warn about. The remedy is not incorrect; its quantifier is one level too coarse, and the coarseness is invisible until a task has two dispatches.

**The remedy that cannot drift: name the base relatively, never symbolically.** `<sha>^..<sha>`, or `git show <sha>` for a single-commit dispatch. A relative expression re-derives the parent from the object itself, so it is correct for whichever dispatch it names, correct on a single-session checkout (where it equals the pre-recorded BASE), and correct when written down and read hours later. **A literal SHA is a fact about an instant**, and on a shared checkout that instant expires in minutes — which is the same decay [[knowledge-log-prompt-surface-measurement-session-log:F-47]] documents, arriving through a different door.

**What caught it, and what would not have.** A routine `git log -1 --format=%P` before generating the package. What did *not* catch it: writing the note while citing [[knowledge-log-prompt-surface-measurement-session-log:F-47]], and re-reading the note on resume. Knowing the class prevented neither the error nor the re-read — consistent with `observer-blindness:OB-1`'s measured finding that four instances of one class in one evening were each committed by an author actively writing about that class.

**What this does not claim.** I have not checked whether the SDD skill's own `review-package` script can be given a relative base, nor whether its other scripts share the literal-SHA assumption. [[knowledge-log-prompt-surface-measurement-session-log:F-47]] already declines the same check; this entry does not close it either.

**Index row:** | F-48 | F-47's remedy names the unit "task", but the thing that needs a base is the DISPATCH — so a fix round re-uses the implementation commit and widens 14× | open |

## Now

Re-checked 2026-12-17 in superpowers 7.1.0 (newest cached): `subagent-driven-development/SKILL.md` line 204 still says "Record BASE (`git rev-parse HEAD`) before dispatching", and lines 248 and 273 still pass that BASE to `scripts/review-package`. No text mentions a shared checkout. The condition of this entry is not met, so the entry stays valid. The skill belongs to the superpowers marketplace, not to this repository.

Measured 2026-12-26 in the Claude Code transcripts since 2026-12-23 12:00: 39 `review-package` calls, 37 of them by one session. That session had loaded the reconnaissance skill with the rule 5 times, and no call used a `<first>^` base: 38 gave a recorded SHA and one a merge base. No range was seen to widen: the 16 ranges with two SHAs that could be read back hold only commits of their own work. So the rule is delivered and not followed, and nothing in this period tested it on a branch that other sessions commit to. The entry stays landed.

Added 2026-12-26, claude-plugins `4a036c63` (merged locally as `3bedf7de`, not pushed): after `review-package`, the Claude Code mod of codescout-companion names the commits of other sessions in the package, by their `Session-Id` trailer, and says how to package only the own ones. It blocks nothing. Replayed on the packages in the transcripts whose commits still exist: 19 of 349 get the line, and the ranges of F-47 and F-48 are among them. A live `claude -p` session got it through native Bash and through `run_command`. It is silent in Codex and in a repository whose commits carry no trailer (this repository writes it). Not known yet: whether an agent that gets the line packages the range again. Close when a session in real use got it and acted on it.

**Promoted from:** [[2026-09-02-f-47-s-remedy-names-the-unit-task-but-the-thing-that-needs-a]]
