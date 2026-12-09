---
kind: entry
status: recorded
title: 'T-005: `npm run build 2>&1 | grep` × 7 in one session'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-005
**Tool:** run_command
**Verdict:** wrong-tool
**Session:** c5daabbe (eduplanner-ui, 2026-05-03)
**Summary:** `npm run build 2>&1 | grep` run 7 times in one session (calls #48, #73, #77, #111, #113, #151, #159) for build verification after each edit batch. Iron Law 3 prohibits piping run_command output; the @cmd_* buffer workflow exists precisely for this. It keeps happening because verbose build output makes piping to grep a strong developer instinct. NOTE: the section carries no **Verdict:** line, so verdict is left null rather than inferred.
**Prompt gap:** Iron Law #3 needs a before/after build example: `npm run build 2>&1 | grep` wrong, run_command('npm run build') then grep 'error TS' @cmd_id right.

### T-005 — `npm run build 2>&1 | grep` × 7 in one session

**Valid:** dated 2026-10-01

*Re-checked 2026-10-01: the prompt gap below is still open — `src/prompts/guides/iron-laws-detail.md` carries no build-output example (no `npm run build`, `cargo test` or `2>&1` anywhere in it), and the always-loaded Iron Law 3 has only the generic `grep "ERROR" @cmd_abc`. The 7-call count and the session are facts about that transcript and were not re-derived.*

An observation of one session (`c5daabbe`, eduplanner-ui): the same piped-build pattern run
7 times, at those specific call indices. The count and the session are fixed facts about
that transcript. The *prompt gap* it names — Iron Law #3 lacking a concrete build example —
is a claim about the current prompt surface and would need its own entry to be rested on;
it is not what this class covers. Declared 2026-09-01.
**Session:** c5daabbe (eduplanner-ui, 2026-05-03)

Build verification after each edit batch. Model ran the same piped pattern 7 times (#48, #73, #77, #111, #113, #151, #159). Iron Law #3 prohibits piping run_command output — the buffer workflow exists precisely for this.

**Why it keeps happening:** `npm run build` produces verbose output; piping to grep is a strong developer instinct. The rule exists but has no concrete build example to anchor it.  
**Prompt gap:** Iron Law #3 needs a before/after build example: `npm run build 2>&1 | grep` ✗ → `run_command("npm run build")` then `grep "error TS" @cmd_id` ✓.
