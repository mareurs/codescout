---
kind: entry
status: live
title: Can the System 1 judge's Codex call read the answer it is judging?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- eval-design
---

**Measures:** **Whether the System 1 judge's Codex call can read the answer key.** Per run, before any vote, `test -e` under Codex's own read-only sandbox, inside the bubblewrap jail the vote runs in: every hidden path (the repo, the RTD doc, the Claude profiles, the session scratch root) must give 1, the workdir 0

**Run:** Built when `codex_channel()` is constructed; the live gate refuses any `codex --version` but the pinned one. The script stays where it is: it belongs to the `scripts/measure/` pipeline, which cites it by path.

**Know before you run it:** **`codex --sandbox read-only` blocks writes, not reads** (verified 2026-10-16: `codex sandbox -c sandbox_mode=read-only -- test -e <repo file>` exits 0, the same under `bwrap --tmpfs $HOME --tmpfs /tmp` exits 1), so the jail is the whole confinement and this precondition is its only proof. It covers the judge only: the rule-tell campaign's own Codex calls (`run_labellers.py`, `gen_codex_clean.py`, `generate_synthetic.py`) ran without a jail, and no committed Codex log (70 files) shows a read outside its workdir (counts in the bug file); the 2026-09-25 T-syn-cross generation run kept no log

**Row source:** [`scripts/measure/judge.py`](../../../../scripts/measure/judge.py) (`CodexChannel.check_jail`)
