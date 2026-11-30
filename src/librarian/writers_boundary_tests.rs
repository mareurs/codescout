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

/// The writers that still name the old catalog: `delete.rs` only, until E8-2 rules on Gone.
const EXEMPT: &[&str] = &[
    // Exempt for `call_gone` only (the stale-row repair: `DeleteResolution::Gone` from
    // `resolve_for_delete`, by key for a committed document the working tree deleted and by hex
    // for an old row); it goes when E8-2 rules on Gone.
    "src/librarian/tools/delete.rs",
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

/// `text` without its test module: everything from the first `#[cfg(test)]` that is followed by
/// `mod`. A `#[cfg(test)]` on anything else (a seam such as a `thread_local!` or a statement) is
/// live code around it, so the scan goes on past it.
fn live_part(text: &str) -> &str {
    const MARK: &str = "#[cfg(test)]";
    let mut from = 0;
    while let Some(at) = text[from..].find(MARK).map(|i| i + from) {
        if opens_a_module(text[at + MARK.len()..].trim_start()) {
            return &text[..at];
        }
        from = at + MARK.len();
    }
    text
}

/// Whether `after` (the text after a `#[cfg(test)]`) opens a module: `mod`, `pub mod` or a
/// restricted `pub(crate) mod`.
fn opens_a_module(after: &str) -> bool {
    let rest = after.strip_prefix("pub").map_or(after, |rest| {
        let rest = rest.trim_start();
        match rest.strip_prefix('(').and_then(|r| r.split_once(')')) {
            Some((_, tail)) => tail.trim_start(),
            None => rest,
        }
    });
    rest.starts_with("mod ")
}

/// The first token of `FORBIDDEN` that the live part of `text` names.
fn forbidden_in(text: &str) -> Option<&'static str> {
    let live = live_part(text);
    FORBIDDEN.iter().copied().find(|token| live.contains(token))
}

#[test]
fn the_live_writers_touch_no_old_catalog() {
    for rel in WRITERS.iter().filter(|rel| !EXEMPT.contains(rel)) {
        let text = std::fs::read_to_string(repo_file(rel))
            .unwrap_or_else(|e| panic!("{rel} cannot be read: {e}"));
        if let Some(token) = forbidden_in(&text) {
            panic!(
                "{rel} names `{token}` outside its test module; a converted writer touches no old \
                 catalog row"
            );
        }
    }
}

#[test]
fn the_exempt_list_names_only_writers() {
    assert!(
        EXEMPT.len() <= 1,
        "the guard is closed: only `delete.rs` (for `call_gone`) may be exempt"
    );
    for rel in EXEMPT {
        assert!(WRITERS.contains(rel), "{rel} is exempt but is no writer");
    }
    for rel in WRITERS {
        assert!(repo_file(rel).is_file(), "{rel} does not exist");
    }
}

#[test]
fn the_scan_sees_live_code_after_a_cfg_test_seam_and_ignores_the_test_module() {
    let seam =
        "#[cfg(test)]\nthread_local! { static X: u8 = 0; }\nfn live() { ctx.catalog.lock(); }\n";
    assert_eq!(forbidden_in(seam), Some("ctx.catalog"));
    let statement = "fn f() {\n    #[cfg(test)]\n    observe();\n    ensure_old_row();\n}\n";
    assert_eq!(forbidden_in(statement), Some("ensure_old_row"));
    let module = "fn live() {}\n#[cfg(test)]\nmod tests {\n    fn t() { ctx.catalog.lock(); }\n}\n";
    assert_eq!(forbidden_in(module), None);
    let restricted_module =
        "fn live() {}\n#[cfg(test)]\npub(crate) mod tests {\n    fn t() { ctx.catalog.lock(); }\n}\n";
    assert_eq!(forbidden_in(restricted_module), None);
    let after_seam_then_module =
        "#[cfg(test)]\nthread_local! {}\nfn live() {}\n#[cfg(test)]\nmod tests { fn t() { row_upkeep::x(); } }\n";
    assert_eq!(forbidden_in(after_seam_then_module), None);
}

/// The scan, run on a real writer file, sees a forbidden token in its live part: `delete.rs` stays
/// exempt for `call_gone` and names the catalog there. When E8-2 drops that exemption this test
/// goes with it.
#[test]
fn the_scan_sees_the_catalog_use_of_the_exempt_writer() {
    let rel = "src/librarian/tools/delete.rs";
    assert!(
        EXEMPT.contains(&rel),
        "{rel} is no longer exempt: drop this test"
    );
    let text = std::fs::read_to_string(repo_file(rel)).unwrap();
    assert!(
        forbidden_in(&text).is_some(),
        "{rel}: the scan sees its live catalog use"
    );
}
