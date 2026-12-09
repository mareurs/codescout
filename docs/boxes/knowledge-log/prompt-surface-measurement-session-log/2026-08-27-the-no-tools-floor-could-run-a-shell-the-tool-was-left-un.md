---
kind: entry
status: done
title: The no-tools floor could run a shell; the tool was left un-denied by a documented ruling whose reason was an untested inference
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-32 — The no-tools floor could run a shell; the tool was left un-denied by a documented ruling whose reason was an untested inference

**Observed:** 2026-08-27. Added `notools-opus` (a negative control for the Opus
half of the design) and ran it. First run, gate 5 FAILED: L1 0.50, L2 3.00,
l0 0.50 — the "no tools" arm fixed the bug.

**Expected:** a floor. The Sonnet twin had scored a clean 0.00 across four runs
against the same deny-list, and I justified the new arm as testing a claim about
*model priors* — "is this task answerable without tools, for a stronger model?"

**Got (from the transcripts, not the score):** the arm called `Monitor` eight
times and used it as a complete Bash replacement — `find`, `grep -rn`, `cat`,
`python3 -c`, and finally a heredoc that patched `src/intl/duties.py` and ran
pytest. `CronList` too. `Monitor` takes a `command` parameter and executes it.
Neither name was in `NOTOOLS_DENY`.

**What that says about the Sonnet floor, which is the point.** The same leaky
list produced `blast-notools`' 0.00 across four runs. That was never evidence
the denial held — it is evidence Sonnet did not go looking. The mechanism has
been incomplete for the entire study and no gate could see it.

**Probable cause — and it is not carelessness, which is why it is worth an
entry.** The omission was *deliberate and documented*. `hidden-info/gen.py`,
where this list originates, contains: *"KNOWINGLY LEFT UN-DENIED, and why none
of them can reach the fixture: … Monitor / Artifact / EnterWorktree /
ExitWorktree / SendMessage — absent from BUILTIN_TOOL_NAMES, i.e. not on the
headless `claude -p` surface at all."*

That sentence contains a **verified fact** (Monitor is absent from
`BUILTIN_TOOL_NAMES`) and an **untested inference from it** (therefore it is not
available headless), written at one confidence, in one breath — and the
inference carries all the load. The list even names the "wider surface registry"
that *does* contain Monitor, two lines above.

I nearly published the wrong cause: CLI 2.1.245 → 2.1.247 since the derivation
looked like obvious version drift. Checked it — `Monitor` appears in **both**
bundles. Not drift. The inference was wrong on the day it was written.

The list also already had a category for this failure mode — *"surface a
deferred tool that could do any of the above"* — holding `ToolSearch` alone.
That mitigation assumed deferred tools are reachable only *through* ToolSearch.
Monitor was called with no ToolSearch call anywhere in the transcript. **An
anticipated failure mode with the wrong mechanism is not a mitigated one.**

There is no allow-list escape: `claude --help` confirms `--allowedTools` is
auto-approval, not restriction. `--disallowedTools` is the only mechanism, so
the floor's denial is exactly as complete as a hand-typed list of names — and a
list is a snapshot of a registry that grows.

**Fix:** `prompt-engineering:e67d419`, patch-id `7e470bc8165b2424`. Four new
categories (run-a-command-by-another-name, delegation, non-file-shaped file
access, worktree entry), a named regression test for the tools actually
observed leaking, and gate 5 now prints each floor's attempted tool names so
the next leak names its own missing entry. Verified by re-running:

    pre-fix   [ FAIL ]  tools attempted: CronList, Monitor      L1 0.50  L2 3.00
    post-fix  [ PASS ]  tools attempted: Bash, Glob, Grep, Read L1 0.00  L2 0.00

Once denial holds, the Opus floor is 0.00 — the same as Sonnet's.

**Severity:** high — the control every other gate rests on was not enforcing
what it claimed, silently, for the whole study.

**Status:** fixed-verified

**Valid:** dated 2026-08-27

**Index row:** | F-32 | The no-tools floor could run a shell — Monitor left un-denied by a documented ruling resting on an untested inference | fixed-verified |
