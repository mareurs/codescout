---
kind: entry
status: fixed
title: box check is silent about entries that cite evidence outside the repository, and most of that evidence is already gone
anchors:
- src/cli/boxes/check.rs sha256:2008f1070ae64fa16fc2c9ccc7822bc8382d9caabea4cb11835fb1dc165ada3a
closed: 2026-12-08
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:857b5cfe-dcdd-4a68-aa56-4f9d376b2e2b'
- '2026-12-01 open -> landed codescout:anonymous'
- '2026-12-08 landed -> fixed codescout:f1253ca4-b7e4-4b78-b7ce-04f6573549b6'
severity: med
status_since: 2026-12-08
---

**Summary:** box entries cite evidence by a path outside the repository (a session scratchpad, `/tmp`, `~/.cache`), and most of those files are already gone. `codescout box check` reports none of it, so a reader learns that the evidence is lost only when they try to open it.

**Symptom:** on `6270eaa3b`, 24 distinct `cc-tmp` or `/tmp` paths appear in entry files under `docs/boxes`, and 3 of them still exist (the AMD GPU entry of runtime/runtime cited a 25th, which `a7a7041d4` moved to `.hidden/`):

```
grep -rhoE '/[^ `]*/\.cache/cc-tmp/[^ `)"]+|/tmp/[A-Za-z0-9._/-]+' docs/boxes --include='20*.md' | sort -u   # 24 paths
# a loop with [ -e "$p" ] over them: exist=3
```

A read-only survey on 2026-11-28 read them by hand: 14 entries in 5 collections cite uncommitted evidence (quality/bugs 3, quality/frictions 2, codescout/prompt-hamsa 7, runtime/residuals 1, runtime/runtime 1, the last one now moved), and 13 of those files are gone. `codescout box check` and `codescout box runtime/runtime check` print no finding.

**Reproduction:** run the two commands above, then `codescout box check`.

**Root cause:** no check reads entry bodies for paths outside the repository. A usage survey of `usage.db` (2026-11-28) shows the habit behind it: over 14 days, 843 of 1,636 runs of a `.py` script ran from a scratchpad and 5 from a box `files/` folder; 17 of 454 evidence-like files written into scratchpads landed in the repository.

**Evidence:** the counts above; the runtime template now tells agents where evidence goes (`files/<entry-key>/`, or `.hidden/<entry-key>/` with `--hidden`).

**Fix:** a `check` finding, in every box, for an entry body that cites a path under a session scratchpad (`cc-tmp`), `/tmp`, `/dev/shm` or `~/.cache`, saying whether the path still exists and naming the remedy (`edit <entry> --attach <path>`, with `--hidden` when it must not be committed). To decide first: what to do with the entries whose path is already gone (one line in the body that says so, or a finding that `reaffirm` silences), and whether a quoted example path counts.

**Tests added:** none yet.

**Resume:** the decision above, then the check in `src/cli/boxes/check.rs` with a test per path family.

## Fix provenance

- **SHA:** `900f2d7057eecc2bc6ec3bc6c5af0c5e7ba287fd` (`experiments`)
- **patch-id:** `568902ee8c77b0e338609555ee36c08cd41e7f2f`

## Closed

Verified 2026-12-08. `900f2d705` adds `outside_paths`, `outside_path_exists` and `outside_evidence` in `src/cli/boxes/check.rs`: `codescout box check` now prints one note for each entry that cites a path under `/tmp`, `/dev/shm`, `~/.cache` or a session scratchpad, says whether the path is gone, and names the remedy. Live: `codescout box check`, `codescout box quality/bugs check` and `codescout box knowledge/adr check` printed such notes today (for example the 2026-11-22 runtime entry citing `/dev/shm/kl-K9qI (gone)`). Tests: `outside_evidence_tests::the_paths_outside_the_repository_are_read_from_prose` and `a_tilde_path_is_looked_up_under_the_given_home`, 2 of 2 pass; the first carries its mutations in a comment. The entry's open decisions were settled by the fix: it is a note, not a finding, and a gone path gets the wording `the files are gone: say in the entry what they held`. The entry's line `Tests added: none yet` was stale.
