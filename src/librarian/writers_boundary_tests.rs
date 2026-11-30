//! The live writers of the librarian (E8-1a) touch no old-catalog row.
//!
//! `WRITERS` lists the writer files of the slice. A file leaves `EXEMPT` when its writer no
//! longer reads or writes the old catalog; from then on the code above its first `#[cfg(test)]`
//! line may not name any token of `FORBIDDEN`.

use std::path::Path;

/// Repo-relative paths of the writer files of this slice.
const WRITERS: &[&str] = &[
    "src/librarian/tools/create.rs",
    "src/librarian/tools/link_derived.rs",
    "src/librarian/tools/link.rs",
    "src/librarian/tools/append_entry_derived.rs",
    "src/librarian/tools/update.rs",
    "src/librarian/tools/lifecycle_anchors.rs",
    "src/librarian/tools/delete.rs",
    "src/librarian/tools/event_create_derived.rs",
    "src/librarian/tools/event_create.rs",
    "src/librarian/tools/augment.rs",
];

/// The writers not yet converted. Each later task deletes its path from this list.
const EXEMPT: &[&str] = &[
    "src/librarian/tools/link_derived.rs",
    "src/librarian/tools/link.rs",
    "src/librarian/tools/append_entry_derived.rs",
    "src/librarian/tools/update.rs",
    "src/librarian/tools/lifecycle_anchors.rs",
    "src/librarian/tools/delete.rs",
    "src/librarian/tools/event_create_derived.rs",
    "src/librarian/tools/event_create.rs",
    "src/librarian/tools/augment.rs",
];

/// What a converted writer may not name outside its test module.
const FORBIDDEN: &[&str] = &[
    "ctx.catalog",
    "crate::librarian::catalog",
    "old_row::",
    "row_upkeep",
    "OldRowFacts",
    "ensure_old_row",
    "refresh_old_row",
    "artifact_store",
];

fn repo_file(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// `text` above its first `#[cfg(test)]` line.
fn live_part(text: &str) -> &str {
    match text.find("#[cfg(test)]") {
        Some(at) => &text[..at],
        None => text,
    }
}

#[test]
fn the_live_writers_touch_no_old_catalog() {
    for rel in WRITERS.iter().filter(|rel| !EXEMPT.contains(rel)) {
        let text = std::fs::read_to_string(repo_file(rel))
            .unwrap_or_else(|e| panic!("{rel} cannot be read: {e}"));
        let live = live_part(&text);
        for token in FORBIDDEN {
            assert!(
                !live.contains(token),
                "{rel} names `{token}` above its test module; a converted writer touches no old \
                 catalog row"
            );
        }
    }
}

#[test]
fn the_exempt_list_names_only_writers() {
    for rel in EXEMPT {
        assert!(WRITERS.contains(rel), "{rel} is exempt but is no writer");
    }
    for rel in WRITERS {
        assert!(repo_file(rel).is_file(), "{rel} does not exist");
    }
}
