---
id: '3e1b59ade3b0686f'
kind: bug
status: open
title: 'BUG: four response-shape defects re-checked from Albert''s batch of eight (references summary, memory recall, memory read of a missing topic, collection create guide)'
owners:
- marius
tags:
- cluster/unclassified
- albert-feedback
- ergonomics
opened: 2026-11-17
severity: low
unverified: Items 2, 3 and 4 are open and were last reproduced on build 325a43f86. Items 2, 6 and 8 of Albert's list were not re-run, and item 5 changed and is not filed here.
---

# BUG: four response-shape defects re-checked from Albert's batch of eight (references summary, memory recall, memory read of a missing topic, collection create guide)

## Summary

Albert's finding A-017 lists eight small response-shape items. Four still reproduce on build `325a43f86`; one changed; three were not re-run. This file holds the four that reproduce. Reported by Albert (batch `albert-feedback-2026-11-part2`).

## Class fit

Item 1 reports a count of the shown subset where the decision needs the total, and item 3 returns a list far wider than the "did you mean" answer needs. Both are results whose scale does not match what the caller needs, which is close to the class "capped result presented as complete". Items 2 and 4 do not fit any class, so the file is held at `cluster/unclassified`, and a split into one file per item is possible.

## Symptom (Effect)

Build `325a43f86`, 2026-11-17:

1. `references(symbol="LibrarianRecoverableError", path="src/librarian/tools/mod.rs")` answers `389 references in 46 files` and every file group is labelled `(7)`. The summary does not say how many are shown against the total.
2. `memory(action="recall", query="outside-root write approval")` returns five hits scored `0.32` to `0.28`, the first unrelated, with truncated `content` (`…`). Scores are flat, so they carry little signal.
3. `memory(action="read", topic="no-such-topic-zz")` now names a nearest topic (`did you mean: zz-probe-shared?`) but still returns all 75 topic names in `available_topics`.
4. `doc(action="create", collection="albert-feedback", …)` re-injects the flat-tracker guide (`kind: tracker`, `status: active`, `entry_prefix`), which does not apply to a lifecycle collection. Seen on the first create of this session.

Not reproduced: `doc(action="get", id="abcd")` now says that no document has the key `abcd` and names the 16-hex id (the wording changed).

Not re-run: `workspace(status)` size (Albert item 2), `edit_file` ack replay naming the handle (item 6), the scratchpad `Write` block by the companion hook (item 8).

## Reproduction

Items 1 to 4 each 1/1 on `325a43f86`. Albert: each 1/1 on `afac1bb72`.

## Environment

Linux, Claude Code, server build `325a43f86` (8 commits behind HEAD `331d23d45`).

## Root cause

Not investigated.

## Evidence

- The calls above, 2026-11-17. Albert's item 7 also has a stream entry of 2026-11-16 in `docs/trackers/streams/experiments-field-test/`.

## Hypotheses tried

None.

## Workarounds

Read `shown` and `total` in the buffered JSON for item 1. Judge a recall hit by reading it.

## Resume

Item 1 is done: `references` says `showing N of T` under its count line and labels a cut group `(7 of 49)`, fixed in `02a1cdd48` and `5f81a5cd1`, verified live on build `87ac8a9e5`. Record: `docs/issues/archive/2026-11-18-references-declares-offset-and-detail-level-ignores-both-and-its-overflow-hint-promises-pagination.md` (id `835b8672bdf8e0c3`). That work also made `offset` real on `references` and refused `detail_level` there.

Item 2 is partly done in `303e34718` (verified live on the build that holds it): `memory(action="recall")` shows a snippet of at most 160 characters that skips markdown headings and prefers the line that shares words with the query, and it writes `created_at` as RFC 3339 UTC whatever form the store holds (epoch seconds, plain date or RFC 3339). Still open for item 2: a relevance floor. The first hit of the original query is still unrelated at similarity `0.32`, and no measured calibration of dense scores exists, so a threshold would be a guess.

Item 3 is done in `a926c0218`, verified live on the build that holds it (82 topics): `memory(action="read")` of a missing topic returns up to five `did_you_mean` names and `available_count`; it returns the full `available_topics` list only when the store has 10 topics or fewer. The limit of 10 is the constant `LIST_IN_FULL_UP_TO` in `topic_not_found_error`.

Item 4 is done in `830137b4c`, verified live on the build that holds it: the result of `doc(create, collection=...)` for an entry now carries `collection`, and `names_path_containing` returns false for such a result, so the `tracker-conventions` section for `doc.create(path~docs/trackers/)` no longer matches. The live call (an entry in `residuals`) delivered the `librarian` guide and no flat-tracker guide. A collection-mode create of a readme still carries no `collection`; this is filed as a residual (`cd3339ba39d4676b`).

Still open: the relevance floor of item 2, **deferred on purpose (2026-11-19, the maintainer's decision; look at it later)**. Measured that day on 24 recall queries over this store (82 topics): relevant hits score 0.31-0.53 and unrelated ones 0.24-0.43, so no fixed floor is defensible (0.36 drops 1 of 8 relevant top hits and keeps about 7 unrelated hits in on-topic queries). A gap of 0.05 or more between rank 1 and rank 2 separated 7 of 8 on-topic queries from all off-topic ones. Two options the data supports: a caller-set `min_score` (default off), or a "no confident match" note when the gap is under about 0.03 and the top score under about 0.40. Not confirmed: the live vector backend (the sqlite-vec store returns `1/(1+dist)`, not cosine), so any value needs its backend scale beside it. The bug stays open until that is decided.

## References

- Ledger entry `2026-11-17-response-shape-and-size-eight-small-ergonomics-items-summary` in `docs/trackers/ledgers/albert-feedback/`.
