---
kind: entry
status: done
title: I selected traces by content-matching a prompt string my own session contained, and published the resulting table as a between-condition finding
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-38 — I selected traces by content-matching a prompt string my own session contained, and published the resulting table as a between-condition finding

**Observed:** 2026-08-27, investigating why eval runs logged empty `thinking`
blocks while some other traffic did not.

**What I did:** to find which runs had reasoning text, I queried Langfuse for
traces in a time window and selected the ones belonging to my probes by
**searching each trace body for the prompt string** (`'windowless room' in
json.dumps(trace)`). I then tabulated thinking-chars by that selection and
published a clean-looking result:

> manual `claude -p` probes — 40+ blocks, 163–2655 chars
> eval-harness runs — 8 blocks, all empty

I filed an issue on that table, listing seven ruled-out causes.

**The table was entirely wrong.** Re-attributing the same traces by
`sessionId` showed **every populated block belonged to my own interactive
session**, and **every** headless probe was empty. The harness-vs-probe axis I
had "measured" did not exist.

**Root cause — and it generalises past this tool.** I was searching a log that
records *my own activity alongside the experiment's*. The prompt string was in
my session because **I had typed it into the shell commands that launched the
probes.** The act of running the experiment put the experiment's identifying
marker into the observer's own record. Content-matching then swept both in and
attributed all of it to the subject.

> **When you search a shared log for evidence of your experiment, you are in
> that log too.** A content match cannot separate the observer from the
> observed; only an identifier the runs themselves carry can.

The failure is quiet in the worst way: it does not error, it does not look
sparse, and it does not look noisy. It produces a **clean table with a large
effect in the direction you expected** — which reads as strong evidence rather
than as an artifact. The eight genuinely-empty rows were real, so the table was
half true, which is what made it convincing.

**What settled it:** an A/B that (a) varies exactly **one** input and (b) matches
results by `session_id` captured from each run's own output, never by content.
Same profile, model, `--permission-mode`, `--strict-mcp-config`, deny-list and
cwd; only `--output-format` differing:

    prompt 1   json -> 0 chars     stream-json -> 538 chars
    prompt 2   json -> 0 chars     stream-json -> 152 chars

Run twice with different prompts *because* I had already been wrong twice.

**Second error, same session, worth pairing:** before the filter bug I had
concluded "no capture defect — the `notools` arm just barely reasons." A fully
tooled 334 s Opus arm was equally empty. Both errors have one shape:
**concluding from a measurement whose selection step I had not checked.** The
first mis-selected an arm, the second mis-selected traces.

**Fix:** `llm-proxy:7824e3f` rewrites the issue with the corrected axis and keeps
the retraction visible rather than editing it away. The bad-filter story is
recorded *in the issue*, because a reader who only sees the final cause would
have no reason to distrust a content-matched table next time.

**Severity:** high — a fabricated between-condition table, published to an issue
tracker, with seven "ruled out" causes resting on it.

**Status:** fixed-verified — corrected axis reproduced twice.

**Valid:** dated 2026-08-27

**Rests on:** [[knowledge-log-prompt-surface-measurement-session-log:F-32]] and [[knowledge-log-prompt-surface-measurement-session-log:W-24]], same session — the third instance of reading a
measurement before checking what it selected.

**Kin:** `F-37` (this log, concurrent session) — same investigation from the other
side, and the two are COMPLEMENTARY rather than contradictory. [[knowledge-log-prompt-surface-measurement-session-log:F-37]] found the
request-side cause (`redact-thinking` beta + absent `thinking.display`) and
verified the fix on STREAMING traffic: opus mean 1,188 chars, sonnet 316. Those
figures match what my own interactive session shows. What my A/B adds is the
residue that verification could not have covered: with `--output-format json` the
text is still empty after that fix, twice, on two prompts. Read together: the fix
works, and it works on the path it was tested on.

Both entries are also the same error one level apart — [[knowledge-log-prompt-surface-measurement-session-log:F-37]] cleared a component
after checking one of its two sides; [[knowledge-log-prompt-surface-measurement-session-log:F-38]] cleared a hypothesis after checking a
selection it never validated. Neither measurement was wrong; both selections
were.

**Index row:** | F-38 | I selected traces by content-matching a prompt string my own session contained, and published the table as a between-condition finding | fixed-verified |
