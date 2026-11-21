---
kind: collection
title: Albert field feedback
commit: new-entries
entry_kinds:
- bug
- friction
- doc-drift
- perf
- win
- note
fields:
  severity:
    type: enum
    values:
    - low
    - med
    - high
  surface:
    type: scalar
  build:
    type: scalar
hot_cap: 12
initial_status: open
key_style: dated
owner: codescout maintainer
stale_after: 30d
statuses:
  open: open
  known: terminal
  fixed: terminal
  wontfix: terminal
---

# Albert field feedback

Findings from Albert's use of codescout branch `experiments-albert` on real work, sent to the maintainer in batches (zip files named `albert-feedback-<YYYY-MM>-part<N>`). This ledger never ends: each new batch adds entries. The rest of each batch (his index, his originals, the environment note, the test log, and the deliverables he built) is kept as received in `docs/trackers/albert-feedback/`, a plain folder beside this ledger, outside the lifecycle layer and the key space. Nothing there is run.

## What goes in an entry

One entry per finding. The entry kind says what it is:

- **bug**: the tool did something wrong. Add the exact call and the output.
- **friction**: the tool worked but cost time, calls or trust.
- **doc-drift**: a doc, skill or README disagrees with the code or with another doc.
- **perf**: a latency or resource finding, with the number.
- **win**: something that worked well and should stay.
- **note**: context for a batch, such as the environment or the test log.

## Statuses

- `open`: not dealt with. Open entries show in the session-start hot view.
- `known`: already filed elsewhere. The entry cites a bug by its file (`docs/issues/...`) and a friction by its entry key (`[[<entry key>]]`: the file name of the entry in `docs/trackers/ledgers/frictions/`, without `.md`). Terminal.
- `fixed`: fixed and re-checked. Terminal.
- `wontfix`: decided against. The entry says why. Terminal.

## Rules

- Duplicate search: `codescout box albert-feedback file` searches the open bugs and the frictions, files the entry, and lists up to three candidates; if a candidate is the same finding, update the new entry to `known` and cite it: a bug by its file, a friction by its entry key.
- Severity: `high` is data loss, a wrong result shown as right, or work blocked. `med` costs two or more calls, or a retry. `low` is cosmetic or recovers in one call.
- Scrub: `codescout box albert-feedback file` swaps the checkout root for `<project>` and refuses a path under `/home/`, `/Users/` or `/tmp/` and a Windows drive path; you still leave out other absolute paths, such as `/usr/` or `~/`, and client or third-party names, secrets and private-project content.
- Raw transcripts and logs stay with the sender and are not filed here.
- File entries with `codescout box albert-feedback file`, not with `doc(create)`: only the verb does the duplicate search and the scrub (a known gap: `doc(create)` has neither).
- Write in English. One finding per entry.

## Entry template

**Did:** the exact call, with paths scrubbed.

**Expected:**

**Got:** quote the output or the error.

**Repro:** the steps, and how often it happened (once, or n/n).

**Evidence:** what the sender kept, and where.

**Cost:** time, a wrong edit, a retry.

**Known?** no, or yes with the bug file (`docs/issues/...`) or the friction key (`[[<entry key>]]`).

**Idea:** optional.
