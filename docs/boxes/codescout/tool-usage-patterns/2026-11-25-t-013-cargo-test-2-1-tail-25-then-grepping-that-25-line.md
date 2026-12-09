---
kind: entry
status: recorded
title: 'T-013: `cargo test 2>&1 | tail -25`, then grepping that 25-line buffer as proof of a clean 3400-test suite'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-013
**Tool:** run_command
**Verdict:** wrong-tool
**Session:** 2026-07-28 — self-inflicted by the assistant while gating a commit
**Summary:** Ran `cargo test 2>&1 | tail -25` to 'check the gate', then `grep -cE 'FAILED|panicked at' @bg_xxx` against the resulting buffer, got 0, and reported the gate green. The buffer held 25 lines of an ~18-binary, 3400-test run. Worse than a plain IL3 violation because the trimmed output still looked like evidence — a `test result: ok` line, a Doc-tests line and a zero-match failure grep were all present and all true of 25 lines; the count of `test result: ok` was 2 where the run has 18 binaries, and that tell went unnoticed. The IL3 gate blocked several other pipes in the same session (find | head, git show --stat | head, docker logs | tail) but not this one, because the pipe was constructed inside a run_command whose left-hand side was `cargo test` AND it was launched with run_in_background: true, so the string reaching the gate differed. Verdict recorded as 'wrong-tool (IL3 violation)'.
**Prompt gap:** The Iron Law states the rule and the anti-pattern list names the `cargo test 2>&1 | grep FAILED` shape, but neither says what a *sufficient* green-gate assertion looks like — a reader who internalises 'don't pipe' can still write grep -c FAILED @buffer and stop. Suggested addition to the progressive-disclosure guide's run_command section: assert completeness (expected binary count, terminal marker), not just absence of failures. Also worth checking whether backgrounded commands bypass the IL3 check.

### T-013 — `cargo test 2>&1 | tail -25`, then grepping that 25-line buffer as proof of a clean 3400-test suite

**Valid:** dated 2026-10-01

**Tool:** `run_command` · **Verdict:** wrong-tool (IL3 violation) · **Observed:** 2026-07-28,
self-inflicted by the assistant while gating a commit.

Ran `cargo test 2>&1 | tail -25` to "check the gate", then ran
`grep -cE 'FAILED|panicked at' @bg_xxx` against the resulting buffer and got `0`. Reported the
gate as green. The buffer held **25 lines**. The grep searched 25 lines of an ~18-binary,
3400-test run and returned a confident zero.

**Why this is worse than a plain IL3 violation.** The usual failure mode of piping to a trimmer
is losing information you then notice is missing. Here the trimmed output *still looked like
evidence*: a `test result: ok` line, a `Doc-tests` line, and a zero-match failure grep. Every
signal a reader uses to conclude "suite is green" was present in the 25 surviving lines, and all
of them were true — of 25 lines. The count of `test result: ok` was 2, which should have been the
tell (the run has 18 binaries), and it was not noticed until a later check happened to print it.

**What the server-side gate does and doesn't catch.** The IL3 enforcement blocked several
*other* attempts in the same session — `find … | head -5`, `git show --stat | head -12`,
`docker logs | tail` — with a clear message. It did not block this one, because the pipe was
constructed inside a `run_command` whose left-hand side was `cargo test` **and** the whole thing
was launched with `run_in_background: true`, so the string reaching the gate differed. Worth
checking whether backgrounded commands bypass the IL3 check. **Checked 2026-10-01:** `run_command("cargo --version | head -1", run_in_background=true)` is refused with `IL3 violation`, so that form no longer bypasses the gate (one probe of one form, not a sweep; the commit that closed it was not identified).

**Correct pattern**, which the same session used successfully afterwards:

```
run_command("cargo test")                       # bare, full output buffered
grep -cE 'test result: FAILED|panicked at' @bg_x # 0
grep -E 'test result:' @bg_x | grep -v '0 failed' # empty = all clean
grep -cE 'test result: ok' @bg_x                 # 18 = every binary reported
grep -cE 'Doc-tests' @bg_x                       # 1 = run reached the end
```

The last two lines are the ones that matter and the trimmed version could not have produced
them: **assert the expected number of binaries reported, and that the run reached its end.** A
failure count of zero over an unknown denominator is not evidence.

**Prompt gap.** The Iron Law states the rule ("run bare, query the buffer") and the anti-pattern
list names the `cargo test 2>&1 | grep FAILED` shape specifically. What neither says is what a
*sufficient* green-gate assertion looks like. A reader who internalises "don't pipe" can still
write `grep -c FAILED @buffer` and stop there. Suggested addition to the
progressive-disclosure guide's run_command section: when asserting a suite is clean, assert
completeness (binary count, terminal marker), not just absence of failures. **Still open 2026-10-01:** no guide under `src/prompts/guides/` carries that advice (a case-insensitive search for *completeness*, *Doc-tests*, *terminal marker* and *binaries reported* finds nothing).
