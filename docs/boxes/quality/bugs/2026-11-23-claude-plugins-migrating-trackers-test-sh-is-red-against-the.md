---
kind: entry
status: fixed
title: 'claude-plugins migrating-trackers.test.sh is red against the current codescout binary: the Step 8 names file holds 5 paths, the test wants 6'
closed: 2026-11-26
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
- '2026-11-26 open -> fixed codescout:3cd6fb7f-6114-4f00-ab36-14fac1c335e4'
severity: medium
status_since: 2026-11-26
unverified: the claude-plugins fix is not committed or released; whether inventory still reports a sidecar the source does not declare (see the context-migration friction)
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

**Root cause (2026-11-23, verified by running `apply` on the fixture):** the test's count of six is stale. Codescout commits `970827aa6` and `8d0deb18b` make `sidecar = "retire"` delete only a sidecar the source declares with `expects_augmentation:`; the fixture does not declare its sidecar, so `apply` reports 5 paths. Not a codescout bug. Details and follow-ups: [[2026-11-23-a-plugin-test-that-pins-how-many-files-trackers-apply]], [[2026-11-23-trackers-apply-leaves-a-sidecar-the-source-does-not-declare]].

**Evidence:** the output above, 2026-11-23.

**Fix:** in the claude-plugins working tree on 2026-11-23, not committed and not released: the test derives its expected count from the apply JSON. 90 passed, 0 failed with `~/.cargo/bin/codescout` and with the self-bin. Close this entry when that commit lands.

**Tests added:** none.

**Resume:** print the apply JSON the test builds the names file from, and compare its written and deleted lists with the six paths the test expects.

## Closed

Fixed in claude-plugins:992d69d ("test(migrating-trackers): derive the names-file count from apply's JSON"). Verified 2026-11-26: `bash codescout-companion/skills/migrating-trackers/migrating-trackers.test.sh` prints `88 passed, 0 failed` against the current codescout binary, with a clean claude-plugins tree. The test no longer pins six paths, so it follows what `apply` reports. Not a codescout bug; the cause was the stale count in the plugin test.
