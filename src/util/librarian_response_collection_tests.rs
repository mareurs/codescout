//! A lifecycle-collection entry answers with a path under `docs/trackers/`, but it is not a flat
//! tracker: the path-keyed tracker guide sections must not match it.

use serde_json::{json, Value};

use super::librarian_response::names_path_containing;
use crate::prompts::guide_index::parse_shape;

/// What `doc(create, collection=…)` answers for an entry in a ledger under `docs/trackers/`.
fn entry_result() -> Value {
    json!({
        "id": "0123456789abcdef",
        "abs_path": "/r/docs/trackers/ledgers/d/2026-11-18-pick-x.md",
        "key": "2026-11-18-pick-x",
        "collection": "d",
    })
}

#[test]
fn a_collection_entry_does_not_name_the_tracker_directory() {
    assert!(!names_path_containing(&entry_result(), "docs/trackers/"));
}

#[test]
fn a_flat_tracker_create_still_names_the_tracker_directory() {
    let flat = json!({"id": "0123456789abcdef", "abs_path": "/r/docs/trackers/flat.md"});
    assert!(names_path_containing(&flat, "docs/trackers/"));
}

#[test]
fn the_tracker_create_section_does_not_match_a_collection_entry() {
    let shape = parse_shape("doc.create(path~docs/trackers/)").unwrap();
    assert!(!shape.matches(Some("doc.create"), &entry_result()));
    let flat = json!({"abs_path": "/r/docs/trackers/flat.md"});
    assert!(shape.matches(Some("doc.create"), &flat));
}
