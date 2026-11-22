---
kind: entry
status: open
title: '`codescout box` lists a root verb under `root verbs:` but cannot run it: `codescout box <verb>` reads the verb as a box key'
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'Not established: whether a root verb has any documented way to run besides `codescout py <script>`; whether `codescout box <verb>` ever ran one on another build.'
---

**Summary:** `.codescout/scripts/<verb>.py` is a root verb, and `codescout box` prints it under `root verbs:`. `codescout box repoint` answers `NOT SHOWN — no collection "repoint" has a readme`. The verb runs only as `codescout py .codescout/scripts/repoint.py`.

**Symptom:** `NOT SHOWN — no collection "repoint" has a readme in docs/trackers/ledgers, streams or temp; pass the key of an existing collection, or the folder of an archived one`.

**Reproduction:** HEAD `0c605e234`. Add `.codescout/scripts/repoint.py` with a docstring. `codescout box` lists `- repoint: ...` under `root verbs:`. `codescout box repoint '{}'` is refused as above. `codescout py .codescout/scripts/repoint.py` runs it.

**Root cause:** Read, not traced further: `run_a_verb` in `src/cli/boxes/mod.rs` takes `key: &str` and every call that reaches a script goes through a box key, so no path runs a verb of the root. `.codescout/harness.md` says a root verb is `scripts/<verb>.py` and does not say how to run it.

**Evidence:** The two outputs above, from one session on 2026-11-22.

**Fix:** None yet. Either run a root verb from `codescout box <verb>` when no box has that key, or stop listing root verbs as if they ran.

**Tests added:** None.

**Resume:** Decide which of the two, then write the test in `src/cli/boxes/mod.rs` next to `a_script_with_a_core_name_is_not_run`.
