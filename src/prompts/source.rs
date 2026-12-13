//! I-01 Phase 1: single-source-of-truth template for the prompt surfaces.
//!
//! The three prompt surfaces (`server_instructions.md`, `onboarding_prompt.md`,
//! `build_system_prompt_draft`) drift independently today — renaming a tool or
//! rewording a section requires coordinated edits across all three. Phase 1
//! introduces `source.md` as the single editable document; a tiny extractor
//! slices each surface out by HTML-comment tag.
//!
//! For now this module *only* parses `source.md`; the actual surface constants
//! still load from their original files (Phase 2 will switch them). Y-C's
//! roundtrip test pins the originals; this module's tests pin that
//! `source.md` reproduces those bytes exactly. When both are green and aligned,
//! Phase 2 (`include_str!("source.md")` + `extract_surface`) becomes a
//! mechanical, low-risk swap.
//!
//! ## Tag layout
//!
//! ```text
//! <!-- @surface NAME -->
//! ...content (verbatim, including trailing LF)...
//! <!-- @end -->
//! ```
//!
//! The opening tag's trailing LF is the boundary; the closing tag is matched
//! literally without stripping. Authoring rule: always end content with a
//! single LF before `<!-- @end -->` so the slice preserves the conventional
//! markdown trailing newline.
//!
//! The parser itself is [`crate::markdown::prompt_markers`], shared with `build.rs` and the
//! markdown edit gate.

/// The one marker parser lives in [`crate::markdown::prompt_markers`]; this path stays for
/// callers.
pub use crate::markdown::prompt_markers::extract_surface;

/// Single-source-of-truth document. Parsed at compile time via `include_str!`
/// so callers (and tests) work against the exact bytes shipped in the binary.
pub const SOURCE: &str = include_str!("source.md");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::prompt_markers::strip_segment_markers;

    // What these two pin: the constants are what `build.rs` wrote to `OUT_DIR` at build time, the
    // test recomputes the slice at test time. They differ if `build.rs` stops stripping `@seg`
    // markers, stops reading the surface from `source.md`, or reads another file. The shipped
    // bytes themselves are pinned by the `prompt_surfaces_*_snapshot` tests in `prompts::mod`.
    #[test]
    fn the_build_script_writes_the_server_instructions_slice_with_seg_markers_stripped() {
        let extracted = extract_surface(SOURCE, "server_instructions")
            .expect("server_instructions surface present in source.md");
        assert_eq!(
            strip_segment_markers(extracted),
            crate::prompts::SERVER_INSTRUCTIONS,
            "the build-script output for server_instructions must equal the source.md slice \
             without its @seg marker lines; a difference means build.rs does not strip them \
             or reads another source"
        );
    }

    #[test]
    fn the_build_script_writes_the_onboarding_slice_with_seg_markers_stripped() {
        let extracted = extract_surface(SOURCE, "onboarding_prompt")
            .expect("onboarding_prompt surface present in source.md");
        assert_eq!(
            strip_segment_markers(extracted),
            crate::prompts::RAW_ONBOARDING_PROMPT,
            "the build-script output for onboarding_prompt must equal the source.md slice \
             without its @seg marker lines; a difference means build.rs does not strip them \
             or reads another source"
        );
    }

    #[test]
    fn unknown_surface_returns_none() {
        assert!(extract_surface(SOURCE, "no_such_surface").is_none());
    }
}
