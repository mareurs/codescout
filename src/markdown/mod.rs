//! Markdown documents as sections: headings, section ranges, heading-addressed edits and
//! frontmatter.
//!
//! A leaf of the crate: it depends on `crate::error` and `crate::util::markdown_fence` only, so
//! the librarian, memory and the tools layer edit markdown without importing `tools`.

pub mod frontmatter;
pub mod headings;
pub mod prompt_assembly;
pub mod prompt_markers;
pub mod section_edit;
