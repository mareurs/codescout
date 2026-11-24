---
kind: entry
status: open
title: probe_tool_surface.py measures target/debug/codescout by default, so it reports a stale tools/list size
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:be5c3984-2bd4-45c8-897a-3b17ba6e951e'
status_since: 2026-11-24
---

**Summary:** `scripts/probe_tool_surface.py` defaults `--binary` to `target/debug/codescout`. The gate and `rb.sh` build other targets, so that binary can be days old, and the probe then reports the `tools/list` of an old build. Anyone sizing a prompt-surface cut from it starts from a wrong baseline.

**Symptom:** On 2026-11-24 the probe printed `tools 21 ... TOTAL 57558` and `doc 19601 chars`. `target/debug/codescout` was built 2026-11-18 12:52; HEAD bf44412a9 was committed 2026-11-24 02:34. Against `target/release/codescout` (built 2026-11-24 03:10) this repo's surface is 20 tools, 38,173 chars, with `doc` not listed.

**Reproduction:** `ls -l target/debug/codescout target/release/codescout; git log -1 --format=%ci; python3 scripts/probe_tool_surface.py | head -3` at bf44412a9.

**Root cause:** `scripts/probe_tool_surface.py:174`: `ap.add_argument("--binary", default=os.path.join(ROOT, "target/debug/codescout"))`. Nothing checks the binary's age against HEAD.

**Evidence:** the two `ls -l` lines above (2026-11-18_12:52:30 and 2026-11-24_03:10:17).

**Fix:** not made. Options: default to the newer of debug and release, or refuse (naming both mtimes) when the chosen binary is older than the newest commit touching `src/`.

**Tests added:** none.

**Resume:** pick the option, add a test that a binary older than HEAD is refused or flagged.
