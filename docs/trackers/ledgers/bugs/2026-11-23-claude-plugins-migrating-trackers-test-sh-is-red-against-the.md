---
kind: entry
status: open
title: 'claude-plugins migrating-trackers.test.sh is red against the current codescout binary: the Step 8 names file holds 5 paths, the test wants 6'
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
severity: medium
status_since: 2026-11-23
unverified: 'which side is wrong: the binary apply JSON (written/deleted lists) or the test expectation of six paths; not investigated'
---

**Summary:** the claude-plugins suite `./tests/run-all.sh` ends with `✗ Failed suites: migrating-trackers.test.sh`. The suite drives the real `codescout trackers` binary, so every claude-plugins release run (`release.sh` step 0 runs `run-all.sh`) stops here.

**Symptom:** run alone, `bash codescout-companion/skills/migrating-trackers/migrating-trackers.test.sh` prints `89 passed, 1 failed`:

```
FAIL: names file -- docs/trackers/demo-log.md
docs/trackers/ledgers/demo-log/2026-01-05-first-finding.md
docs/trackers/ledgers/demo-log/2026-01-12-third-finding-row-only.md
docs/trackers/ledgers/demo-log/archive/2026-01-09-second-finding.md
docs/trackers/ledgers/demo-log/readme.md
```

The assertion is `[ "$(wc -l < "$NAMES")" -eq 6 ]` (`migrating-trackers.test.sh:226`); the names file printed above holds 5 lines. The two following checks (`git add --pathspec-from-file`, `staged set equals the names file`) pass.

**Reproduction:** claude-plugins `main` at `c3515bc`, codescout binary `0.15.0`, `git_sha c655a9881`, dirty (`codescout version`), resolved from `/home/marius/.cache/codescout/self-bin/df0e72e5e42bba4c8b2b339836bb844e/codescout`. Run the command above.

**Root cause:** not investigated. The names file is built from the apply JSON (Step 8, `migrating-trackers.test.sh:221`), so either `trackers apply` now lists one path fewer than before, or the test's count of six is stale.

**Evidence:** the output above, 2026-11-23.

**Fix:** not started.

**Tests added:** none.

**Resume:** print the apply JSON the test builds the names file from, and compare its written and deleted lists with the six paths the test expects.
