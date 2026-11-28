---
kind: entry
status: live
title: How often do agents err or repeat a call, and how do they recover?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- tool-usage
---

**Measures:** Agent friction from `.codescout/usage.db`: `err_family` coverage by tool, immediate-repeat rate ([[2026-08-15-tool-usage-investigation:TU-7]]'s discriminator), calls-to-recovery, consecutive-error runs, and the unclassified population

**Run:** `python3 scripts/friction-probe.py [--days N] [--calibrate] [--null-detail] [--json] [--rows mcp\|door]`. The script stays where it is: `tests/test_friction_probe.py` and `tests/test_friction_probe_door.py` load it by path, and `src/legibility/mod.rs` and `scripts/measure/README.md` cite it.

**Know before you run it:** Defaults to `session_id` (per-process, correct), **not** `cc_session_id` (wrong on ~31% of rows). `--calibrate` compares against [[2026-08-15-tool-usage-investigation:TU-7]] before you believe anything else. **An immediate repeat is the next call of the session, which may be a sibling issued in the same assistant turn before the error existed**: the server handles siblings one after another, so `started_at` of a sibling is later than the earlier call's `called_at` and cannot tell a retry after reading from a parallel batch (measured 2026-11-23 on `write_blocked_read_only`: the `started_at` test read 10 of 11 repeats as retries; the transcripts showed 7 of 9 refusals were one parallel turn and 0 were unchanged retries). Only the transcript, by message id, tells them apart. Bounded by the 30-day retention sweep — every count is a floor. By default `call:<tool>` rows (`codescout call`, the door) are left out of every count (`--rows mcp`), so a door call is not read as a session of one or a `<null>` client; `--rows door` reads them on their own terms (next rows)

**Compare mode.** Before/after across a cutoff, **mix-adjusted**

**Run:** `python3 scripts/friction-probe.py --split-at "<UTC>" --clean-only`

**Know before you run it:** Handles workload mix (direct standardisation), dirty builds (`--clean-only`), and reports reconnect blending. Prints `do not quote the delta until the power line is satisfied` — heed it: as of 2026-08-20 a 24h window is **4.6× short** of the data needed

**Door view.** Box verbs, `codescout py` scripts and door calls from the `call:<tool>` rows: calls per unit (`call:box/<key>/<verb>`, `call:py/<script>`, `call:doc/<action>`) split into ok, refusal (exit 2) and failure; the same repeat, recovery and error-run analyses; `--split-at` per unit with the same effect, noise and power lines; `--adoption`: calls, distinct conversations and classes per unit, first and last use

**Run:** `python3 scripts/friction-probe.py --rows door [--unit call:box/bugs/] [--include-nested] [--split-at 'YYYY-MM-DD HH:MM:SS'] [--adoption [--exclude-session CC_ID]... [--since 'YYYY-MM-DD HH:MM:SS']] [--json]`; its own suite: `python3 -m pytest tests/test_friction_probe_door.py`

**Know before you run it:** **The class comes from the exit code.** A build with recorder change `fd85f5206` (patch-id `227b441387e10ebd`) stores the process exit of a `codescout box` or `codescout py` run in `command_exit` and the label `door` in `client_name`; the probe reads the class from `command_exit` (2 is a refusal, any other value a failure). A row of an older build, and any row with no exit, takes the exit from the stored text (`exit code N`, with or without a colon); that text rule is permanent, because it is the only path for rows of binaries not yet rebuilt (other profiles, worktrees) and for rows the sweep keeps. Only a run (`call:box`, `call:py`) stores an exit; a `codescout call` (`call:doc`) stores NULL for a success and an error alike (it ends with exit 1 on an error, but the recorder does not know it), so **a failed / recorded rate over `command_exit` is not defined for `call:doc`**, and a `call:doc` error is a failure by the text rule. `codescout box <key> check` exits 1 when it finds something, and its row is a `success` with exit 0 (the check ran). A `codescout py` run killed by a signal stores 128+N. Exit 2 is the box contract: refused, nothing written. `NOT DONE` is not a marker: 13 of 82 refusals carry it (2026-11-21 on). **A nested row is left out by default**: a verb's helper call inside the verb's run (`edit` inside `provenance`). The rule is interval containment inside one conversation, so a sibling call inside a longer door call is mislabelled (a shared endpoint counts as inside). On 2026-11-23, 2,759 of 6,592 door rows were nested; the tightest parent of each was a script verb or a `codescout py` script, never a core verb, except one `call:doc/get` whose only container was a sibling `call:doc/find`. A row with no `started_at` is never nested. **The session key is `cc_session_id`; its accuracy on door rows is not measured** (on MCP rows it is wrong for ~31% of calls). **A call with no `cc_session_id` has the key `door-<pid>`**: 1,328 of 5,241 `call:doc` rows in the last 3 days (2026-11-23), 1,267 of them one identical hook `find`. `--adoption` counts these apart (`no conv`) and leaves them out of `conversations`; `--exclude-session` cannot remove them; in the repeat and recovery tables each is a conversation of its own, and the header prints their count. **The corpus holds hook calls and test-suite runs**: rows with fixture ids and a `.worktrees/...` project root carry an agent's `cc_session_id`, so a fixture failure (`call:doc/nonexistent`) reads as agent friction; filter with `--unit`. **The repeat and recovery tables are grouped by `<unit> [<class>]`** (door errors have no `err_family`) and read the DOOR calls of a conversation only: "immediate" means the next door call, with any number of MCP calls between. **`--split-at` counts refusals and failures together as its error rate**; `class_split` and the text print the classes apart, so a fix that turns crashes into refusals shows there and not in the rate. The per-unit split table hides a unit with fewer than 40 calls in both arms. An adoption count says who called a unit, not who succeeded. A verb's output and the steps inside a verb are not seen. The probe reads stored text, so a verb whose message changes splits its repeat signature. Bounded by the 30-day retention sweep: every count is a floor. Reconciled 2026-11-23 over the last 3 days with `--include-nested` (so it reconciles the classes, not the nesting rule or the default output): 6,592 door calls, 6,434 ok, 83 refusals, 75 failures, 0 other, equal to hand SQL on `usage.db`. Hand SQL used `LIKE 'exit code 2:%'`, which does not see a bare `exit code 2` (3 of 164 door errors; the probe reads both).

**Row source:** [`scripts/friction-probe.py`](../../../../scripts/friction-probe.py)
