---
kind: entry
status: done
title: 'Anchored specs: a spec or plan names the code it rests on'
closed: 2026-12-17
created: 2026-11-29
entry_kind: stream
log:
- '2026-11-29 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## Now

(2026-11-29, session `2911e011`, from git at `f2f6e9051`.) Steps 1 and 2, S3, S5 and S6 are built and on `experiments`. S3 and S6 were built by session `c9d44e71`. S5 is six commits (`b2dbd0806` to `75b86f1a6`) plus its review minors in `f2f6e9051`: a path has one spelling, a duplicate anchor counts once, `-->` and line breaks in a target or reason cannot end or split the block, a block is shorter than 400 bytes, and a call that names no spec or plan spawns no document lookup. The full gate was green on 2026-11-29 at `2f7b541d0`; it has not run since `f2f6e9051`.

26 of the 27 live specs carry anchors, one commit each. The one left out is `2026-05-09-bug-tracker-template-design.md`: it describes files and rules that no longer exist, so no symbol is true of it. Several anchored specs still describe the old `docs/trackers/` layout or removed code (`tracker-lifecycle`, `lifecycle-tools-part-1`, `frictions-box`, `box-pattern`, `entry-id-cross-host-collision` Component B, `entry-validity-and-attestation` Layer 5); their prose was not changed.

Open: nothing is owed on this stream. A reader who finds one of those specs stale amends the spec and runs `codescout anchors <doc> --reaffirm`. The measurements in the design spec (§ Measurement) start from 2026-11-29.

## Decisions

The spec holds them: `docs/superpowers/specs/2026-11-29-anchored-specs-design.md` (operator split: gone at commit, changed at read; builder check). Do not restate them here.

## Where it is

2026-11-29: `experiments` at `833f4048d`. No branch for this stream.

## Why

[[2026-11-29-a-spec-s-mechanism-paragraph-named-lifecycle-temp-and]]. Related stream: [[2026-11-29-session-scratch-box-build-step-3-of-the-box-lifetimes-spec]], whose spec Task 5 anchors.

## Closed

Swept 2026-12-17. Its Now says nothing is owed on this stream, and codescout anchors exists. A reader who finds a stale spec amends it and runs codescout anchors <doc> --reaffirm.
