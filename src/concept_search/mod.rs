//! Concept-shaped grep: decides whether a grep pattern is a concept query.

pub mod detect;
pub mod parse;

pub use detect::{
    detect, query_words, GrepEvent, GrepHits, Scope, Source, Verdict, DETECTOR_VERSION,
    FLOOR_SCORE, THRESHOLD,
};
pub use parse::{
    hits_from_grep_value, hits_from_stdout, pending_from_command, pending_from_grep_input, Pending,
};
