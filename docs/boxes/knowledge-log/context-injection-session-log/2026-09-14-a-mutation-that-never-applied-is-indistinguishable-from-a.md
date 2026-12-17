---
kind: entry
status: promoted
title: a mutation that never applied is indistinguishable from a surviving mutant
closed: 2026-12-17
created: 2026-09-14
entry_kind: friction
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-7 — a mutation that never applied is indistinguishable from a surviving mutant

**Valid:** dated 2026-09-14

**Severity:** high
**Status:** mitigated

**Observed:** Mutation-testing `principal-stamp.mjs`, five `sed` mutations were
applied to the production file, each expected to red a specific assertion. M1 —
inserting `permissionDecision: 'allow'`, the one mutation guarding a permission
escalation — reported **21/21 green**. Read at face value that is a surviving
mutant: the assertion is blind and the guard is decorative.

It was nothing of the kind. The `sed` pattern matched six leading spaces; the
hook indents that line with four. **The mutation never applied.** The suite was
green because the production file was unchanged, and a no-op mutation and a
surviving mutant produce byte-identical output: `Total: N. Pass: N. Fail: 0.`

Re-run with the correct indentation and a `diff` printed before the test, M1
kills `no-permission-decision` cleanly (`expected=null got=allow`).

**Cost if uncaught:** the conclusion available from the green run was "the
absence assertion does not discriminate". The two repairs that invites are
rewriting an assertion that was already correct, or recording in a commit
message that the escalation guard is unverified. Both are worse than no mutation
run, because each carries the authority of having measured.

**Why the existing law does not cover it.** `CLAUDE.md` § *Testing Discipline*
says *demand an observed RED, never an assertion's existence*, and *mutate the
PRODUCTION path, not the test's inputs*. Both were obeyed here. The unstated
third step is that **the mutation's arrival is itself unverified** — a `sed` that
matches nothing exits 0 and prints nothing, so the instrument reports success for
having done nothing. Same shape as the laws it sits beside: the refuting outcome
leaves no artifact.

**Mitigation — SUPERSEDED THE SAME DAY, and the replacement is a tool rather than a
habit.** This entry originally prescribed printing `diff <orig> <mutated>` between the edit
and the test run. The reasoning holds and the method does not: **`scripts/mutation-probe.sh`
exists** (committed 12:17, made reachable from `CLAUDE.md` at 12:30 by `82df49ca`), and
`CLAUDE.md` § *Testing Discipline* now prohibits hand-rolling a mutation in the shared tree
outright. Reach for the script.

It answers this entry by construction — `scripts/mutation-probe.sh:147` refuses unless the
pattern occurs **exactly once**, and its own comment at `:187` states [[knowledge-log-context-injection-session-log:F-7]]'s claim verbatim.
So the check is no longer a thing to remember between the edit and the run; it is a
precondition of the run happening.

And it closes a cost this entry never priced. Every mutation recorded here was applied to
the **shared checkout**, which publishes a red byte-identical to a real regression to every
other session's `cargo test` — and the window is not bounded by my process, because
`cargo test` returning *is* the build lock freeing, so a queued peer is aimed at the
instant the revert runs. The script mutates an isolated worktree: measured 87 s + 2.8 G
once, then **11 s per run, faster than the shared tree**. The safer path is also the
quicker one, which is why this is a straight supersession and not a tradeoff.

**The original diff mitigation is kept above only as the reasoning.** Do not follow it as a
procedure — following it means hand-rolling in the shared tree, which is the practice the
corpus moved past between this entry being written and being read.

**Rests on:** `sed` exiting 0 on zero matches — true of GNU sed and POSIX. Any
find-and-replace mutation tool has the same property.

**A SURVIVING MUTANT HAS THREE READINGS, NOT TWO** — noticed 2026-09-14 on reading
`1371ba87`, committed by sessionId `f3c594ce-c424-40d3-a603-9693cfef3f63` shortly after
this entry and arrived at independently. That record publishes two readings of "no test
killed it": **untested** (write the test) and **unreachable by any test that could be
written** (change production code for a seam — no amount of test-writing fixes it). Both
presuppose the mutant EXISTED. [[knowledge-log-context-injection-session-log:F-7]] is the third: **the mutation never applied**, so the
green came from a world containing no mutant at all.

The three take three different repairs, which is why collapsing them is expensive:

| reading | what the green means | repair |
|---|---|---|
| untested | mutant ran, no assertion covers it | write the test |
| unreachable | mutant ran, no writable test can drive it | give production code a seam |
| **never applied** | **no mutant ran** | re-run under `scripts/mutation-probe.sh`, which refuses a pattern that does not occur exactly once |

Their entry's own warning applies recursively here: reading a survivor as "untested" sends
you to write a test that cannot exist, and the failure of that attempt reads as your own
incompetence rather than a missing seam. Reading a NO-OP as a survivor sends you to repair
an assertion that was already correct — and that failure reads as the guard being
undefeatable, which is the most convincing wrong conclusion of the three.

Check the cheap branch first: a diff costs one line and eliminates the third reading
outright, leaving their two-way decision intact and correct.

**Not claimed:** that this is one promotable class with `1371ba87` and `F-143`
(`39fd478a`, "a red that clears cannot name its own cause"). All three share a shape — two
causes emitting one observable, with a natural reading that picks the wrong one — but that
shape is broad enough to fit much of § *Testing Discipline* already, and a class claimed
from three same-day entries is the kind of tally this repo has been wrong about before.
Recorded as an adjacency to check, not a cluster.

**Index row:** | F-7 | 2026-09-14 | high | tooling | mitigated | A mutation that never applied is indistinguishable from a surviving mutant |

## Closed

**Promoted to:** docs/conventions/testing-discipline.md
