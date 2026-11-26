---
kind: entry
status: live
title: Would a changed commit hook have refused real past commits?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- hooks
---

**Measures:** **Whether a changed commit hook would have refused real past commits.** Replays a pre-commit script over history *by execution*: for each non-merge commit with a parent it builds a throwaway repo whose `HEAD` is the parent and whose index is the commit's tree, runs a CANDIDATE and a BASELINE script in it, and prints the 2x2 of their verdicts (`0,0` both accept; `0,1` the candidate newly refuses; `1,0` it accepts what the baseline refused; `1,1` both refuse). The hook is its own firing oracle, so nobody re-derives "when would this gate have fired" by hand

**Run:** `codescout py <attached probe-hook-replay.py> --script <hook> --paths <dirs> --since <date> --jobs 16 [--baseline-script F \| --baseline-rev REV] [--json]`; its own suite: `bash tests/probe-hook-replay.sh`

**Know before you run it:** **Read `0,1` against `1,1`**: commits the baseline also refused were made without the hook enforcing, so they are the noise floor and not false refusals of the candidate. **Only a hook that is a function of `HEAD`, the index and the files under `--paths` replays faithfully.** `pre-commit-ledger-counts.py` qualifies; `pre-commit-foreign-index.sh` and `pre-commit-unreviewed-content.sh` read a stage log and transcripts, which this replay does not provide, so they see an empty version of them. **The cost is the hook under test, not the probe:** one run of the ledger hook is about 6 s and building the repo is 0.09 s (2026-10-16), so 3 commits took 40 s serial and 105 commits took 91 s at `--jobs 16` on 64 cores. The replay stages the WHOLE commit; a session that committed by pathspec may have shown the hook less. Merge and root commits are skipped. **A rule newer than the history shows up as `1,1`:** replayed over 2026-09-03 to 2026-10-16 (1,135 commits), today's ledger hook refuses 501, and 496 of those 501 are one rule (`the Index table stores mechanism status again`) that did not exist yet. They sit in early September: 494 of 648 commits in 2026-09-03..15, then 4 of 357 in 2026-09-16..30 and 0 of 127 from 2026-10-01. Split `1,1` by period and by first refusal line before you read `0,1`, and replay only the window in which the rules under test existed. **Exit status 3 means nothing was replayed and is never a clean result**; a warning prints when the baseline refuses more than half. **For an empty window use a date just after the history ends:** on git 2.56.0 `git log --since=2999-01-01` (and 2100) returns the newest commit. Cross-checked 2026-10-16 against a hand-derived replay of the ledger gate for October: 4 events in 3 commits by hand, 3 commits by the probe
