---
kind: collection
title: Albert field feedback
lifetime: ledger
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
rank:
- "-severity"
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

Findings from Albert's use of the branch `experiments-albert`, sent in batches. The ledger never ends. The rest of each batch (his index, originals, notes, deliverables) is kept as received in `docs/trackers/albert-feedback/`; nothing there is run.

## What goes in an entry

One entry per finding. **bug**: the tool did something wrong; add the exact call and the output. **friction**: it worked but cost time, calls or trust. **doc-drift**: a doc, skill or README disagrees with the code or another doc. **perf**: a latency or resource number. **win**: something that worked well and should stay. **note**: context for a batch (environment, test log).

## Statuses

`known`: already filed elsewhere; cite a bug by its file (`docs/issues/...`) and a friction by its key (`[[<entry key>]]`: the file name in `docs/boxes/quality/frictions/` without `.md`). `fixed`: fixed and re-checked. `wontfix` says why.

## Rules

- File with `file`, not `doc(create)`: only the verb does the duplicate search and the scrub. It lists up to three candidates from the open bugs and the frictions; if one is the same finding, update the new entry to `known` and cite it.
- Severity: `high` is data loss, a wrong result shown as right, or work blocked. `med` costs two or more calls, or a retry. `low` is cosmetic or recovers in one call.
- Scrub: `file` swaps the checkout root for `<project>` and refuses a path under `/home/`, `/Users/` or `/tmp/` and a Windows drive path. You still leave out other absolute paths (`/usr/`, `~/`), client or third-party names, secrets and private-project content.
- Raw transcripts and logs stay with the sender.

## Entry template

**Did:** the exact call, paths scrubbed. **Expected:** **Got:** the output or error, quoted. **Repro:** the steps, and how often (once, or n/n). **Evidence:** what the sender kept, and where. **Cost:** time, a wrong edit, a retry. **Known?** no, or the bug file or friction key. **Idea:** optional.
