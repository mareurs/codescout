---
kind: collection
title: Measures of semantic search quality
commit: new-entries
entry_kinds:
- probe
- measurement
fields:
  topics:
    type: list
  source:
    type: scalar
hot_cap: 12
initial_status: live
key_style: dated
lifetime: ledger
statuses:
  live: open
  retired: terminal
  superseded: terminal
template: probes
template_version: 1
---

# Measures of semantic search quality

Standard measure of `search_by_description`: a gold set of questions, each with the file that
must appear, scored as recall@5 and MRR per project.

## Entries

- `probe`: the protocol and the attached script (`run.py`) with its gold set. One probe per gold set.
- `measurement`: one run of a probe. It names the probe, the project, the index commit, the build and the
  numbers, and lists each miss with its rank.

## Rules

- Fix the expected file of a question before the first run. Never edit a gold question after you have seen a result. Add a new question instead.
- Write each question as a concept, not as a name that grep finds. A question with the exact symbol measures grep, not semantic search.
- Run each project against its own index. State the index commit: an index that is behind HEAD changes the numbers.
- Report the denominator with every number, and each miss with its rank. Never report a bare percentage.
- Compare only runs of the same probe version. A changed gold set is a new probe that supersedes the old one.
