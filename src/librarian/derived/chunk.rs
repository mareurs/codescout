//! The pure chunk builder: the line-anchored, entry-tagged pieces an artifact is embedded as,
//! and the hit a semantic search reports for one of them. No database type is named here;
//! `catalog/chunk.rs` stores and reads the rows.

use sha2::{Digest, Sha256};

use crate::librarian::entry_token::entry_tokens_by_line;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkRow {
    pub chunk_id: String,
    pub artifact_id: String,
    pub chunk_ix: usize,
    /// 1-indexed line **in the file**, frontmatter included. See
    /// [`build_chunks`]'s `line_offset`: this is the coordinate space the
    /// number is published in, so it is the one it is stored in.
    pub start_line: usize,
    /// 1-indexed, inclusive, **in the file**. See [`ChunkRow::start_line`].
    pub end_line: usize,
    pub entry_token: Option<String>,
    /// Which chunk of its entry this is, 1-based, and how many there are.
    ///
    /// `None` when the chunk belongs to no entry (a ledger's preamble, a
    /// non-ledger document). Both are `Some(1)` for an entry that fits in one
    /// chunk, so a consumer never has to distinguish "not part of a series"
    /// from "part 1 of 1" — the pair is either wholly absent or wholly present.
    ///
    /// WHY: an entry longer than `chunk_size` becomes several chunks, and a hit
    /// on the fourth of them previously arrived indistinguishable from a hit on
    /// a whole short entry. The reader could not tell they were holding a
    /// fragment, and nothing in the response said how much was missing. The
    /// span alone does not carry it either: `end_line - start_line` describes
    /// the fragment, never the entry.
    ///
    /// Counted over CONSECUTIVE runs of one token, not globally — see
    /// [`build_chunks`].
    pub entry_part: Option<usize>,
    /// Total chunks in this chunk's entry. See [`ChunkRow::entry_part`].
    pub entry_parts: Option<usize>,
    pub content: String,
    pub content_hash: String,
}

/// Chunk `body` at the librarian's grain: heading depth 6, so `####`-defined
/// entries start their own chunk. `chunk_size` is the CHARACTER budget and
/// stays 2,048 (512 tokens) — see the plan's Global Constraints before
/// touching it.
///
/// `line_offset` is how many lines sit ABOVE `body` in the file it came from —
/// the frontmatter block, for a librarian artifact. It is added to every
/// returned range, so [`ChunkRow`]'s `start_line` / `end_line` mean
/// **the line in the FILE, in every ChunkRow that exists** — freshly built or
/// read back out of `artifact_chunk`. One meaning is the whole point: these
/// numbers leave the process through `doc(action="find", semantic=)`'s `matched`
/// block, where a caller opens the file at them. Publishing body-relative
/// numbers as file lines put every hit on a tracker short by the frontmatter's
/// height, landing inside the PREVIOUS entry — measured 2026-09-02 at 7793 vs
/// a true 7808, see
/// `docs/issues/archive/2026-09-02-chunk-line-ranges-are-body-relative-but-published-as-file-lines.md`.
/// A caller with nothing above its body passes `0`; there is deliberately no
/// 3-argument form that means `0` implicitly, because an implicit `0` is
/// exactly how that defect was shipped.
///
/// The offset is applied AFTER the entry-token lookup and must stay there:
/// `entry_tokens_by_line` is computed over `body`, so its keys are
/// body-relative. Folding `line_offset` into `raw.start_line` before the lookup
/// leaves every range correct and slides every token onto the WRONG chunk —
/// measured under mutation 2026-09-03: the preamble inherited `W-2` while the
/// real `W-2` chunk read `None`.
pub fn build_chunks(
    artifact_id: &str,
    body: &str,
    chunk_size: usize,
    line_offset: usize,
) -> Vec<ChunkRow> {
    let tokens = entry_tokens_by_line(body);
    let mut rows: Vec<ChunkRow> =
        codescout_embed::chunker::split_markdown_with_depth(body, chunk_size, 0, 6)
            .into_iter()
            .enumerate()
            .map(|(ix, raw)| {
                let mut hasher = Sha256::new();
                hasher.update(raw.content.as_bytes());
                ChunkRow {
                    // Placeholder — replace_chunks assigns or preserves the real id.
                    chunk_id: String::new(),
                    artifact_id: artifact_id.to_string(),
                    chunk_ix: ix,
                    // Keyed on the UNSHIFTED line — see the note above.
                    entry_token: tokens.get(raw.start_line).cloned().flatten(),
                    // Assigned in the second pass below: a chunk cannot know how many
                    // siblings its entry has until every chunk exists.
                    entry_part: None,
                    entry_parts: None,
                    start_line: raw.start_line + line_offset,
                    end_line: raw.end_line + line_offset,
                    content: raw.content,
                    // Over `content` only, so re-chunking a file at a corrected
                    // offset preserves every hash — which is why the migration off
                    // body-relative ranges costs no re-embedding: replace_chunks
                    // keeps the id and the vector and re-syncs the position.
                    content_hash: format!("{:x}", hasher.finalize()),
                }
            })
            .collect();

    // Second pass: number each chunk within its entry.
    //
    // Over CONSECUTIVE runs, not a global group-by. `entry_tokens_by_line`
    // reports the token in SCOPE at a line, so an entry's chunks are always
    // adjacent — but a token can legitimately reappear later in a file (a
    // ledger's archive section re-stating an old id, a document quoting one),
    // and a global group-by would then merge two unrelated stretches into one
    // series and report "part 2 of 9" for a chunk that is part 2 of 3. Runs
    // cannot make that mistake, and cost the same single pass.
    let mut i = 0;
    while i < rows.len() {
        let Some(tok) = rows[i].entry_token.clone() else {
            i += 1;
            continue;
        };
        let mut j = i;
        while j < rows.len() && rows[j].entry_token.as_deref() == Some(tok.as_str()) {
            j += 1;
        }
        let total = j - i;
        for (k, row) in rows[i..j].iter_mut().enumerate() {
            row.entry_part = Some(k + 1);
            row.entry_parts = Some(total);
        }
        i = j;
    }
    rows
}

/// The [`ChunkGrain::Artifact`] builder: ONE row spanning the whole `body`.
///
/// Not expressible as [`build_chunks`] with a large `chunk_size`, and the reason
/// is worth stating because it is the natural first attempt:
/// `split_markdown_with_depth` starts a new section at **every** heading of level
/// ≤ depth before it ever consults the character budget, so a 1 MB `chunk_size`
/// still returns one chunk per heading. The budget bounds a section, it does not
/// merge them.
///
/// `line_offset` means what it means in [`build_chunks`] — lines above `body` in
/// the file — and is applied for the same reason: these numbers leave the process
/// through `doc(action="find", semantic=)`'s `matched` block as FILE lines.
///
/// `entry_token` is `None` by construction, not by omission. A whole-document
/// chunk belongs to no single entry, and naming the first one would make
/// `matched.entry` assert an entry the vector mostly is not about — a wrong
/// answer where `None` is a true one.
///
/// An empty `body` yields no rows, matching [`build_chunks`] (whose
/// `split_markdown_with_depth` early-returns on empty). Whitespace-only content
/// is left to the caller's `content.trim().is_empty()` filter, again matching.
pub fn build_single_chunk(artifact_id: &str, body: &str, line_offset: usize) -> Vec<ChunkRow> {
    if body.is_empty() {
        return Vec::new();
    }
    let mut hasher = Sha256::new();
    hasher.update(body.as_bytes());
    vec![ChunkRow {
        // Placeholder — replace_chunks assigns or preserves the real id.
        chunk_id: String::new(),
        artifact_id: artifact_id.to_string(),
        chunk_ix: 0,
        entry_token: None,
        // Deliberately `None`, not `Some(1)`/`Some(1)`. At artifact grain the
        // chunk spans the WHOLE body and belongs to no entry, so "part 1 of 1"
        // would be a false claim of completeness about an entry that was never
        // identified — the same wrong answer a fragment gives, and the reason
        // `entry_token` is `None` here too.
        entry_part: None,
        entry_parts: None,
        start_line: 1 + line_offset,
        end_line: body.lines().count() + line_offset,
        content: body.to_string(),
        content_hash: format!("{:x}", hasher.finalize()),
    }]
}

/// Hash of the exact input a chunk's vector is embedded from: the artifact title and the
/// composed chunk text, which are the two things `EmbeddingService::embed_artifact` joins.
///
/// Deliberately NOT `ChunkRow::content_hash`. That covers the chunk's bytes only, and the
/// composed text also carries the entry's title, so a heading rename changes the input of
/// every mid-entry chunk while every `content_hash` stays identical (see `replace_chunks`,
/// "The reuse key is incomplete"). A skip keyed on `content_hash` would leave those chunks
/// embedded under a title that no longer exists anywhere in the corpus.
///
/// The embedding model is not part of the hash: the embedder exposes no identity to hash.
/// A model or backend switch therefore needs `reembed=true`, which already is its documented
/// lever, or a dimension rebuild, which clears every marker.
pub fn embed_input_hash(title: Option<&str>, text: &str) -> String {
    let mut hasher = Sha256::new();
    // Length-prefix the title so ("ab", "c") and ("a", "bc") cannot collide.
    let title = title.unwrap_or("");
    hasher.update((title.len() as u64).to_le_bytes());
    hasher.update(title.as_bytes());
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// The chunk that matched, when the store is chunk-keyed.
///
/// `None` means the hit came back without a resolvable chunk row — a stale
/// vector, or an artifact-grain store. A caller rendering a snippet should fall
/// back to the artifact rather than treat this as an error.
#[derive(Debug, Clone)]
pub struct ChunkHit {
    pub chunk_id: String,
    pub chunk_ix: usize,
    pub start_line: usize,
    pub end_line: usize,
    pub entry_token: Option<String>,
    /// Which chunk of its entry this is, and how many there are — see
    /// [`ChunkRow::entry_part`](crate::librarian::derived::chunk::ChunkRow::entry_part).
    /// `None` for a chunk belonging to no entry, and also for any row indexed
    /// before the columns existed; a consumer must treat absence as "unknown",
    /// never as "part 1 of 1".
    pub entry_part: Option<usize>,
    pub entry_parts: Option<usize>,
    pub content: String,
}

/// The largest `k` a semantic `find` widens its KNN to, on the old catalog's path
/// ([`semantic_find`]) and on the derived index's (`find_semantic_derived::semantic_page`).
// cap-class: RESULT_CAP catalog.semantic_k — probed
pub(crate) const K_CAP: usize = 8000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_chunks_carries_line_ranges_and_entry_tokens() {
        let body = "# Log\n\npreamble\n\n## W-81 — a title\n\nbody text\n";
        let rows = build_chunks("a", body, 2048, 0);
        assert!(rows.len() >= 2, "preamble and entry are separate chunks");
        assert_eq!(rows[0].entry_token, None, "the preamble is inside no entry");
        // Pinned to real output (verified by a one-off probe run before writing
        // this): chunk 0 is the discriminating case for an off-by-one — it's
        // the only chunk here whose end is not the file's last line, so an
        // inclusive vs exclusive end-line reading would disagree on it. The
        // brief's `w.start_line <= 5 && w.end_line >= 7` is one-sided in BOTH
        // directions and cannot see `start_line.saturating_sub(1)` or
        // `end_line + 1` — both mutations survived the old assertion.
        assert_eq!((rows[0].start_line, rows[0].end_line), (1, 4));
        let w = rows
            .iter()
            .find(|r| r.entry_token.as_deref() == Some("W-81"))
            .unwrap();
        assert_eq!(
            (w.start_line, w.end_line),
            (5, 7),
            "range brackets the entry exactly"
        );
    }

    /// A long entry becomes several chunks, and each says which of them it is.
    ///
    /// LOAD-BEARING FIXTURE SIZE: `chunk_size` is 60 here, not the production
    /// 2,048, so the entry actually splits. At 2,048 this body is one chunk per
    /// entry, every chunk is `1 of 1`, and the test passes against an
    /// implementation that hardcodes both — it would assert nothing.
    #[test]
    fn each_chunk_of_a_split_entry_says_which_part_it_is() {
        let long = "filler text that goes on and on. ".repeat(12);
        let body =
            format!("# Log\n\npreamble\n\n## W-1 — short\n\nbrief\n\n## W-2 — long\n\n{long}\n");
        let rows = build_chunks("a", &body, 60, 0);

        let w2: Vec<_> = rows
            .iter()
            .filter(|r| r.entry_token.as_deref() == Some("W-2"))
            .collect();
        assert!(
            w2.len() > 1,
            "fixture must actually split W-2 or this test asserts nothing; got {} chunk(s)",
            w2.len()
        );
        let n = w2.len();
        for (i, r) in w2.iter().enumerate() {
            assert_eq!(r.entry_part, Some(i + 1), "parts number from 1 in order");
            assert_eq!(
                r.entry_parts,
                Some(n),
                "every sibling reports the same total"
            );
        }

        // A one-chunk entry is `1 of 1` — present, not absent. A consumer must
        // never have to tell "not part of a series" from "part 1 of 1".
        let w1: Vec<_> = rows
            .iter()
            .filter(|r| r.entry_token.as_deref() == Some("W-1"))
            .collect();
        assert_eq!(w1.len(), 1);
        assert_eq!((w1[0].entry_part, w1[0].entry_parts), (Some(1), Some(1)));

        // The preamble belongs to no entry and claims no part.
        let pre = rows
            .iter()
            .find(|r| r.entry_token.is_none())
            .expect("preamble");
        assert_eq!((pre.entry_part, pre.entry_parts), (None, None));
    }

    /// A token that reappears later in a file starts a NEW series.
    ///
    /// This is the whole reason `build_chunks` counts over consecutive runs
    /// rather than a global group-by, so without this test that choice is a
    /// comment rather than a behaviour. Under a global group-by the two
    /// stretches merge and the first `W-9` chunk reports `1 of 2` — a specific,
    /// checkable, false claim about how much the reader is holding.
    #[test]
    fn a_token_appearing_twice_is_two_series_not_one() {
        let body = "# Log\n\n## W-9 — first\n\nalpha\n\n## Z-1 — other\n\nbeta\n\n## W-9 — again\n\ngamma\n";
        let rows = build_chunks("a", body, 2048, 0);
        let w9: Vec<_> = rows
            .iter()
            .filter(|r| r.entry_token.as_deref() == Some("W-9"))
            .collect();
        assert_eq!(
            w9.len(),
            2,
            "fixture must produce two separate W-9 stretches"
        );
        for r in &w9 {
            assert_eq!(
                (r.entry_part, r.entry_parts),
                (Some(1), Some(1)),
                "each run is its own series: a global group-by would say 1-of-2 / 2-of-2"
            );
        }
    }

    #[test]
    fn a_line_offset_shifts_every_range_and_moves_no_entry_token() {
        // Guards the ARITHMETIC site. The threading site — whether production
        // ever passes a non-zero offset — is guarded separately in
        // indexer.rs's `a_stored_chunks_range_points_at_that_text_in_the_file`;
        // one kill here says nothing about the other, per the once-per-site law.
        let body = "# Log\n\npre\n\n## W-2 — second\n\nbeta\n";
        let at_zero = build_chunks("a", body, 2048, 0);
        let at_four = build_chunks("a", body, 2048, 4);

        assert_eq!(at_zero[0].start_line, 1, "offset 0 is still body-relative");
        assert!(
            at_four
                .iter()
                .any(|r| r.entry_token.as_deref() == Some("W-2")),
            "LOAD-BEARING: the fixture must contain an entry token, or the \
             token half of this test is vacuous"
        );
        assert_eq!(at_zero.len(), at_four.len());

        for (z, f) in at_zero.iter().zip(at_four.iter()) {
            assert_eq!(f.start_line, z.start_line + 4);
            assert_eq!(f.end_line, z.end_line + 4);
            // The token is keyed on the UNSHIFTED line and must NOT travel with
            // the range. Folding the offset in before `tokens.get(..)` leaves
            // every range correct and slides every token one entry along:
            // measured, the preamble inherited `W-2` and the real `W-2` chunk
            // read `None`. No range assertion can see that.
            assert_eq!(f.entry_token, z.entry_token);
            // The hash is over `content` alone, so shifting the coordinate
            // space preserves it. That is not a detail — it is why correcting
            // the offset on an already-indexed corpus costs no re-embedding:
            // replace_chunks matches on (chunk_ix, content_hash), keeps the id
            // and the vector, and re-syncs the position fields only.
            assert_eq!(f.content, z.content);
            assert_eq!(f.content_hash, z.content_hash);
        }
    }

    #[test]
    fn a_huge_chunk_size_still_splits_build_chunks_at_every_heading() {
        // LOAD-BEARING, and the reason `build_single_chunk` exists as code rather
        // than as a number. `split_markdown_with_depth` starts a section at every
        // heading of level <= depth BEFORE consulting the character budget, so the
        // budget bounds a section and can never merge two. The shortcut this reds
        // is "artifact grain is just build_chunks with a big chunk_size", which
        // compiles, runs, and silently keeps chunk-grain costs at every heading.
        let body = "# A\n\nx\n\n## B\n\ny\n\n### C\n\nz\n";
        let rows = build_chunks("a", body, 1_000_000, 0);
        assert_eq!(
            rows.len(),
            3,
            "headings split regardless of the character budget"
        );
    }

    #[test]
    fn a_single_chunk_spans_the_whole_body_and_claims_no_entry() {
        let body = "# Log\n\npreamble\n\n## W-1 — first\n\nalpha\n\n## W-2 — second\n\nbeta\n";

        // The CONTRAST is the assertion. Without this leg, a build_single_chunk
        // that returned the first section only would satisfy everything below on
        // a fixture that happened to be single-section anyway.
        let chunked = build_chunks("a", body, 2048, 0);
        assert!(
            chunked.len() >= 3,
            "fixture must be multi-chunk at chunk grain or this test proves nothing (got {})",
            chunked.len()
        );

        let rows = build_single_chunk("a", body, 0);
        assert_eq!(rows.len(), 1, "artifact grain is exactly one row");
        let r = &rows[0];
        assert_eq!(r.content, body, "the WHOLE body, not its first section");
        assert_eq!(
            (r.start_line, r.end_line),
            (1, 11),
            "the range brackets the entire document"
        );
        assert_eq!(
            r.entry_token, None,
            "a whole-document chunk belongs to no single entry — None is the true \
             answer, and naming W-1 would be a wrong one"
        );
        assert_eq!(r.chunk_ix, 0);
    }

    #[test]
    fn a_single_chunks_range_is_file_relative_like_every_other_chunk_row() {
        // Same coordinate space as build_chunks, for the same reason: these
        // numbers leave the process as FILE lines through `matched`. A grain
        // switch must not change what a line number means.
        let body = "# A\n\nx\n"; // 3 lines
        let rows = build_single_chunk("a", body, 7);
        assert_eq!(
            (rows[0].start_line, rows[0].end_line),
            (8, 10),
            "1+offset ..= lines+offset"
        );
    }

    #[test]
    fn an_empty_body_yields_no_rows_at_either_grain() {
        // Absence assertions, so the sibling call is what makes them mean
        // anything: the claim is that the two grains AGREE on empty, and a
        // build_single_chunk that returned a row for "" would break the
        // `items.is_empty()` contract indexer.rs's empty-body test relies on.
        assert!(build_single_chunk("a", "", 0).is_empty());
        assert!(
            build_chunks("a", "", 2048, 0).is_empty(),
            "the behaviour being matched"
        );
    }
}
