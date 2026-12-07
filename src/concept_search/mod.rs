//! Concept-shaped grep: decides whether a grep pattern is a concept query.

pub mod detect;

pub use detect::{
    detect, query_words, GrepEvent, GrepHits, Scope, Source, Verdict, DETECTOR_VERSION,
    FLOOR_SCORE, THRESHOLD,
};
