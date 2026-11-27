---
kind: entry
status: done
title: Small defects in the anchor and timeline verbs found by the task reviews
closed: 2026-11-27
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: task reviews of the box timeline, 2026-11-22
status_since: 2026-11-27
---

**Open.** Each is small; none changes a verdict.

- `anchor/mod.rs`: a tree-sitter parse failure is reported as `BadForm` (`bad anchor target`); `NotFound` and `Ambiguous` texts do not name the file (callers prefix the target); (done in dee61137f: `parse_target` drops `./`, `//` and `/./`, so one file has one spelling and two spellings are one anchor;) a `u32` subtraction; `BadAnchor(0)` is a sentinel; no round-trip test for a heading with spaces.
- `prepare`: files marked assume-unchanged or skip-worktree defeat the HEAD rule; only the root `.gitignore` is read, not nested ones. A `PreparedAnchors` newtype would enforce that the binary hashes (every in-crate caller goes through `prepare`, the seam is `pub(crate)`).
- `timeline/load.rs`: after deleting one of two same-key files the survivor resolves to `Err(One)`; `hash_in_worktree` builds a whole `Loader` per call; data types sit in the I/O module.
- `timeline.rs`: per-box `timeline` filters by collection key, not folder, so a live and an archived stream that share a key leak items into each other; a dead `--help` branch; (done in `1ec744727`, patch-id 5f16a707a31d0c4a766e52ed5994f8454198ae3f: `flag_value` refuses a following flag as a value, and a repeated flag is refused for `--at`, `--since` and `--entry`; `--json --json` is still accepted.)
- `check.rs`: the lines for `AnchorGone` and `RestsOnUnreadable` reasons and the `not judged: {e}` problems line are not flattened or clipped.
- (done in 463ae0aa8: the card line says `help <verb>`.) `help decisions` lists only `decisions`, but the card sent a reader of `supersede` there.
- `write.rs` tests: no test for a failed `set_anchors` in `supersede`; no `add --anchor` test under `commit: new-entries` showing the committed file holds the anchor; one test comment claims an archived refusal it does not exercise.

## Closed

Fixed on experiments: 493d97b6e (assume-unchanged and skip-worktree files are refused by prepare), 6c171a467 (Unparsable, AnchorsNotAList, saturating_sub), 558dcb4bd (a box's timeline filters by folder), 2a4d031e8 (the survivor of a deleted same-key twin resolves), ff2861a20 (check prints one line per finding), ee9f3975c (add --anchor under commit: new-entries). Did not hold: the heading round-trip test exists, and timeline.rs has no --help branch. Stays by ruling: the nested .gitignore (no wrong result), the PreparedAnchors newtype (a design idea), hash_in_worktree Loader cost (not measured), data types in load.rs (a refactor), --json --json (lenient by the ADR). Open gap: no test for a failed set_anchors in supersede.
