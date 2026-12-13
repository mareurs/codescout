# Task 4 report: the segment anchor form

Commit: f396f9e12 `feat(anchors): the segment form path.md#@<segment>`

## RED / GREEN
- RED: `scripts/with-slot.sh cargo nextest run --lib anchor::` did not compile (no `AnchorTarget::Segment`, `AnchorError::SegmentNotFound`, `SegmentAmbiguous`).
- GREEN: same filter, 62 passed. Then `-E 'test(anchor) | test(timeline) | test(boxes::) | test(cli::)'`: 2079 passed. Clippy (`--features local-embed` and `--no-default-features`, `-D warnings`) clean. rustfmt check clean.

## Verified before changing
- `parse_target` splits at the first `#`; a path ending `.md` with a fragment was a Heading, any other path a Symbol. The new arm sits before the Heading arm: `.md` + fragment starting `@` is a Segment; name checked with `is_segment_name`, else `BadForm` (`#@`, `#@Bad`, `#@a_b`, `#@-a`). `a.rs#@x` stays a Symbol (test pins it).
- `Source::cut` works on text already line-end-unified; `heading_text` returns the raw slice. `segment_cut` returns `segment_text` as-is (`"B\n"`, as the brief says); `hash_text` normalises trailing blanks/whitespace, so the hash is stable over LF/CRLF/CR (tested).
- Heading hash rule untouched (`heading_text` not changed; test shows a heading cut in a file with `@seg` lines still includes everything as before).
- The compiler named no non-exhaustive `match` over `AnchorTarget`/`AnchorError` (other matches have `_`/`Err(_)` arms). Behavioural addition: `src/cli/anchor_gate.rs` maps `SegmentNotFound` to "the segment is removed or renamed" (as for headings). `timeline/load.rs` only builds targets in tests; its drift/gone reporting goes through `Display`.
- `anchors_overlap` in `src/memory/intent/boxes.rs` is string-based (path + fragment); `#@a` vs `#@b` do not overlap, same as headings. No change.

## Changes
- `src/librarian/lifecycle/anchor/mod.rs`: `Segment` variant, `path()`, `Display` (`path#@name`), `SegmentNotFound`/`SegmentAmbiguous` (+ `Display`: segment named, ambiguous lists marker lines), `parse_target`, `segment_cut`, doc comments, 9 tests.
- Help text: `src/cli/anchors.rs`, `src/librarian/lifecycle/anchor/prepare.rs` (3 comments), `src/cli/boxes/core.rs` (`add` summary), `src/cli/boxes/write.rs` (`--anchor` needs-a-target message). `reaffirm`/`supersede` help lists no forms; unchanged.

## Manual check (scratch repo, built binary copied to the scratchpad)
Fixture `/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/475155e2-5664-42bc-ae5e-c201e7800a13/scratchpad/seg-fixture`: `codescout anchors s.md --anchor 'rules.md#@two-b'` wrote the anchor and printed `fresh`; `#@nope` -> "segment `nope` not found in the file"; `#@Bad` -> BadForm text; editing segment `one` left `two-b` fresh, editing `two-b` printed `changed`.

## Concerns
- `docs/` text elsewhere (specs, `boxes.rs` doc comments at L316/454/851) still lists three forms; not changed (history docs / comments, not agent-facing help).
- The commit-time hook warned nothing; no files outside my paths were touched.

Ledger checked: none
