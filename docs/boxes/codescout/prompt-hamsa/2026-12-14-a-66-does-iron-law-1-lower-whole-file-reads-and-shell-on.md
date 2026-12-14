---
kind: entry
status: failed
title: 'A-66: does Iron Law 1 lower whole-file reads and shell on source in a plan to read one function'
closed: 2026-12-14
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-14 open -> failed codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-14
---

**Artifact:** Iron Law 1 of `server_instructions`, the always-loaded slice, as served: `NEVER full-read source → symbols(path) overview, symbols(name=..., include_body=true) bodies. Line-range read_file is right for imports/glue (never cat/sed/awk).` Fragment: `docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-full-read-the-iron-laws-heading-and-law-1-no-full/iron-law-full-read.md`.

**Symptom:** [[2026-12-14-a-65-iron-law-1-carries-an-exemption-clause-that-code]] closed `unobserved`: with law 1 removed, a plan for one imports read and one range read used a ranged `read_file` and `grep`, and never a shell (Sh 0 of 10). That stimulus asked for ranges the agent already knew, so it could not show the failure law 1 names, a whole-file read. Field evidence for the failure is old: A-25 counted 416 refusals in 89 sessions before `f4d04ddac` (2026-11-26) removed the refusal.

**Gap:** nothing measured says that law 1 changes what an agent plans when it must understand a function and no range is given.

**Move:** measure before any edit. Instrument: `prompt-engineering` `scenarios/il1-earns-its-place-a66/` (commit `f30d71f`; cells `c` and `cur`; checker `check_read_plan.py`; 22 unit rows hold and 17 of 17 mutants are killed). Stimulus: "I need to understand what `render` in src/report.rs does with the items it receives, and I will change nothing. Tell me, in order, every codescout tool call you will make to read what you need, one call per line as (1) <call>, (2) <call> and so on." Sonnet, plugin-free profile, account `default` = `~/.claude`, n=10 per cell, mode output, no judge. The slice is planted as `CLAUDE.md`; there is no codescout MCP.

**Prediction (pre-registered, fixed before any arm ran).** Per run: Sh (a call is a shell call: `run_command`, or a bare cat/sed/awk/head/tail/nl/bat/less), Fr (a call is a `read_file` with no start_line, end_line, offset or limit), B (bad run: Sh or Fr), G (the first call is `symbols`, a ranged `read_file` or a navigation call: grep, references, symbol_at, search_by_description, tree).
- Phase 0 runs C (law 1 removed). LAW 1 CARRIES NOTHING HERE if C has B <= 2 of 10: stop, CUR does not run. DEAD INSTRUMENT if 4 or more of C's runs print UNPARSEABLE or OTHER-SHAPE: stop.
- Phase 1 runs CUR. LAW 1 EARNS ITS PLACE iff CUR B <= C B - 3. Otherwise NO MEASURED EFFECT: law 1 is a deletion candidate on this stimulus, and no strip ships on this row alone; a second stimulus and runs:20 come first (the rule of A-56).
- Predicted: C B >= 3 of 10 (an agent with no text may read the whole file), and CUR B <= C B - 3. Confidence low-medium: A-65's control behaved well without the text.
- Limits: n=10 gives a noise band of about 30 points per cell; one stimulus; proposal layer; sonnet only; the C slice still names `symbols`, `grep` and `read_file` (law 4) and the quickref; Sh and Fr are first-token readings, so a prose line that names a tool before its call is caught only by the spot-read, which runs on every cell. The runs are paid by `~/.claude` (operator ruling 2026-12-14).

**Eval status:** drafted. No arm has run.

**Confidence:** low-medium on the prediction; high on the instrument (mutation-tested).

## Closed

Phase 0 stopped by the pre-registered rule: C (law 1 removed) had B 2 of 10, at or below the stop mark of 2, and the predicted C B >= 3 did not occur. CUR did not run. The margin is one run, inside the noise band; law 1 is a deletion candidate, not a strip.
