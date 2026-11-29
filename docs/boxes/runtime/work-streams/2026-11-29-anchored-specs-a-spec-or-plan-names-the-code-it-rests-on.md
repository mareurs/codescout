---
kind: entry
status: open
title: 'Anchored specs: a spec or plan names the code it rests on'
created: 2026-11-29
entry_kind: stream
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
status_since: 2026-11-29
---

## Now

(2026-11-29, session `2911e011`, from git at `75b86f1a6`.) Steps 1 and 2 are built and on `experiments`: `codescout anchors`, the anchor gate and the lifetimes spec anchored (`f99d3f551`). S5 is built and on `experiments` (six commits, `b2dbd0806` to `75b86f1a6`): a call that names a live spec or plan whose anchors changed or are gone carries one line of at most 400 bytes, once per agent for each state of drift. A live check on a built server passed: the line came once on the first read and not on the second. The full gate has not run on this stream.

Open, in order:

- Anchor the live specs that have no anchors, about five symbols each, one commit per spec (this session is on it).
- A plan for S3 (edit-time push), then S6 (writer's line).
- The design spec's S5 text still has the old block head `anchors of {doc}:`; the built head is `N of M anchors changed since written: ...`.
- Deferred minors of the S5 review: `spawn_blocking` on every call that names an existing file (test `in_scope` first), `-->` inside a target or reason closes the comment, `specs//s.md` gives a second ledger key, duplicate anchors count twice, a call that gets both the box block and the stale block has no test, the 400-byte check allows exactly 400.

## Decisions

The spec holds them: `docs/superpowers/specs/2026-11-29-anchored-specs-design.md` (operator split: gone at commit, changed at read; builder check). Do not restate them here.

## Where it is

2026-11-29: `experiments` at `833f4048d`. No branch for this stream.

## Why

[[2026-11-29-a-spec-s-mechanism-paragraph-named-lifecycle-temp-and]]. Related stream: [[2026-11-29-session-scratch-box-build-step-3-of-the-box-lifetimes-spec]], whose spec Task 5 anchors.
