//! Memory by intent: one Rust core behind a thin `memory` tool.
//!
//! `text` holds the pure section functions (string in, string out) that the topic and box
//! paths both build on. `topic` applies one verb to one section of a topic under its write lease.

pub mod text;
pub mod topic;
