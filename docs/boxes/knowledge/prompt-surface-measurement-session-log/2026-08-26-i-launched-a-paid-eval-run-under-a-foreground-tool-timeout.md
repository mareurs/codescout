---
kind: entry
status: done
title: I launched a paid eval run under a foreground tool timeout; the timeout killed it mid-session
closed: 2026-08-26
created: 2026-08-26
entry_kind: friction
status_since: 2026-08-26
archived: 2026-12-01
---

## F-25 — I launched a paid eval run under a foreground tool timeout; the timeout killed it mid-session

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, Task 9 Step 3, the first paid step of the blast-radius eval.

**What I did:** launched the pilot driver with `nohup … &` inside `run_command`, then
`sleep 20; head` in the same command, with `timeout_secs=60`. I reached for `nohup` and `&`
*because* I had correctly predicted the run would outlive any tool timeout — 4 sessions at a
300s per-session timeout is up to ~20 minutes.

**Got:** the tool timed out at 60s and the driver died with it. `pgrep` found nothing, the
round directory was empty, and the driver log stopped at `── running blast-pos-cs …`,
frozen at its start timestamp. The `nohup` did not save it: `&` leaves the background
process holding the stdout pipe open, so the tool never sees EOF, times out, and takes the
process group down. The tool's own hint says exactly this and names the fix
(`run_in_background: true`, which spawns via a log file instead).

**Cost:** a partial, unmeasurable spend. `~/.prompt-tdd/blast-radius-golden/` was
re-published at the kill time, so the arm's `setup.commands` had run and a Claude Code
session was live when it died. Not free, not recoverable, and it produced no scoreable log —
the worst shape a spend can take.

**Root cause, and why the reasoning was half-right:** I identified the hazard (a tool
timeout must not kill a paid run) and then picked a mechanism from general shell habit
rather than from this tool's documented one. `nohup` detaches from SIGHUP; it does not
detach the *pipe*, and the pipe is what the timeout is keyed to. The harness has a
first-class answer, and I had not read for it before spending.

**Generalisable rule:** anything that costs money or takes minutes goes out under
`run_in_background: true` on the FIRST launch — never a foreground call with a generous
timeout, and never `nohup … &` as a substitute for it. Poll the returned `@bg_*` handle.
The cost asymmetry is total: backgrounding a fast command wastes nothing, while
foregrounding a slow paid one burns spend and yields no evidence.

**Related:** this is the same class as the ledger's standing warning that a broken
instrument surfaces as a plausible number — here it surfaced as a plausible *log*, with a
correct header, a correct round dir and a correct arm banner, that simply stopped. Nothing
in the output says "killed".

**Severity:** med — small absolute spend, zero data, and it would recur on every future
pilot step (Steps 4 and 5 are longer than Step 3) if not written down.

**Status:** fixed-verified — relaunched under `run_in_background: true`; the run proceeded
past the point where the first attempt died.

**Index row:** | F-25 | I launched a paid eval run under a foreground tool timeout; the timeout killed it mid-session | fixed-verified |
