---
kind: entry
status: not-a-friction
title: 'box find: the root view matches only the exact phrase, while box <key> find falls back to every word, so the root missed 3 ADRs that knowledge/adr find returned'
closed: 2026-12-20
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-20 inbox -> not-a-friction codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: b979af4a-f3a8-4f06-8bc8-df209a3f70e3
severity: low
status_since: 2026-12-20
tool: box
---

**What happened:** 2026-12-20, codescout checkout. `codescout box find "default kind"` printed "1 of 1114 live entries of 49 boxes hold "default kind"" and listed one residual. `codescout box knowledge/adr find "default kind"` listed 3 ADRs (box-v2 partition, a box verb does what the agent meant, a read keeps the handle). A collection find that finds no phrase says "searched for the entries that hold every word of it"; the root find did not fall back and gave no note.

**Cost:** an agent that searches the root for recorded decisions before a fix (the natural first call) misses the ADRs it should weigh.

**Fix wanted:** the root find takes the same every-word fallback and note as `box <key> find`.

## Closed

Wrong claim, filed without reading the code. The root find falls back to every word only when no box holds the phrase (`src/cli/boxes/read.rs`, test `find_all_searches_by_word_only_when_no_box_holds_the_text`: "One box now holds the text: that entry is the answer, with no note"). A residual held "default kind", so the root answered with it; knowledge/adr held no such phrase, so it fell back. One rule, two scopes. The CLAUDE.md line that cited this friction was corrected in the same session.
