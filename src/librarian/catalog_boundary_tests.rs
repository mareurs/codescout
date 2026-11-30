//! The boundary of the old catalog module (`src/librarian/catalog/`), which E8 deletes.
//!
//! Live code lives outside it. `MOVED` lists each item that left, with the file that now
//! defines it; a definition line for it under `catalog/` would bring the dependency back.

use regex::Regex;
use std::path::{Path, PathBuf};

/// `(kind and name, destination file)`: an item that left `catalog/`. A definition line is
/// `pub`, `pub(crate)` or `pub(super)`, then the kind and name, as `home_lines<'a>` has.
const MOVED: &[(&str, &str)] = &[
    ("fn home_lines", "src/librarian/text/event_text.rs"),
    ("fn splice_under_home", "src/librarian/text/event_text.rs"),
    (
        "fn render_event_section",
        "src/librarian/text/event_text.rs",
    ),
    ("fn splice_relation", "src/librarian/text/link_text.rs"),
    ("fn label_for_rel", "src/librarian/text/link_text.rs"),
    // `augmentation.rs`: the entry-section text.
    (
        "struct PendingSection",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "struct PendingIndexRow",
        "src/librarian/text/entry_section.rs",
    ),
    ("enum RowAnchor", "src/librarian/text/entry_section.rs"),
    (
        "fn splice_pending_section",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn render_pending_section",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn body_entry_heading_level",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn body_claimed_indices",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn entry_high_water_key",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "const ENTRY_HIGH_WATER_PREFIX",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "const ENTRY_PREFIX_KEY",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "const EXTERNAL_PREFIX_KEY",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "const SHARED_ENTRY_PREFIXES",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn raw_declared_prefixes",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn declared_prefixes_from_frontmatter",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn declared_external_prefixes",
        "src/librarian/text/entry_section.rs",
    ),
    ("fn claimed_prefixes", "src/librarian/text/entry_section.rs"),
    ("fn ledger_key_note", "src/librarian/text/entry_section.rs"),
    ("fn next_index", "src/librarian/text/entry_section.rs"),
    // Items the brief's list did not name, and the move rule moves: no database type in the
    // signature, and live code outside `catalog/` and `cutover/` calls them (or a moved item does).
    (
        "fn refuse_undeclared_prefix",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn declared_snapshot_anchor",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "const SNAPSHOT_ANCHOR_KEY",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn snapshot_block_range",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn snapshot_block_last_line",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn cite_did_not_resolve",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn cite_is_ambiguous",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn prefix_owners_among",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn claims_an_owned_prefix",
        "src/librarian/text/entry_section.rs",
    ),
    (
        "fn refuse_taken_prefixes_among",
        "src/librarian/text/entry_section.rs",
    ),
    // `dual_write.rs`: the twin-write text.
    ("struct TwinWrite", "src/librarian/text/twin_write.rs"),
    ("struct TwinWhat", "src/librarian/text/twin_write.rs"),
    ("fn document_label", "src/librarian/text/twin_write.rs"),
    ("fn without_path", "src/librarian/text/twin_write.rs"),
    ("fn with_sentence", "src/librarian/text/twin_write.rs"),
    ("fn frontmatter_mark", "src/librarian/text/twin_write.rs"),
    (
        "fn find_unrecorded_section",
        "src/librarian/text/twin_write.rs",
    ),
    ("fn entry_text", "src/librarian/text/twin_write.rs"),
    ("fn entry_write_failed", "src/librarian/text/twin_write.rs"),
    // `TwinWrite::undo` calls these, so they move with it.
    ("enum SectionRollback", "src/librarian/text/twin_write.rs"),
    (
        "fn restore_section_after_failed_commit",
        "src/librarian/text/twin_write.rs",
    ),
    (
        "fn twin_rollback_sentence",
        "src/librarian/text/twin_write.rs",
    ),
    // `cite_text.rs`: the cite text.
    ("const CITES_LABEL", "src/librarian/text/cites.rs"),
    ("fn cites_line", "src/librarian/text/cites.rs"),
    ("fn with_cites", "src/librarian/text/cites.rs"),
    (
        "fn another_repository_refusal",
        "src/librarian/text/cites.rs",
    ),
    // `rekey.rs`, moved whole.
    ("enum RekeyMode", "src/librarian/text/rekey.rs"),
    ("struct RekeyReport", "src/librarian/text/rekey.rs"),
    ("fn retarget_token", "src/librarian/text/rekey.rs"),
    ("fn rekey_ledger_text", "src/librarian/text/rekey.rs"),
    ("fn rekey_sidecar", "src/librarian/text/rekey.rs"),
    // `chunk.rs`: the pure chunk builder. The database half (`replace_chunks`, `chunks_for`) and
    // `ChunkGrain` (read by the indexer, no moved item takes it) stay.
    ("struct ChunkRow", "src/librarian/derived/chunk.rs"),
    ("fn build_chunks", "src/librarian/derived/chunk.rs"),
    ("fn build_single_chunk", "src/librarian/derived/chunk.rs"),
    ("fn embed_input_hash", "src/librarian/derived/chunk.rs"),
    // `find.rs`: the chunk a semantic hit names, and the widening cap both semantic paths read.
    ("struct ChunkHit", "src/librarian/derived/chunk.rs"),
    ("const K_CAP", "src/librarian/derived/chunk.rs"),
    // `artifact.rs`: the row type, and its test builder.
    ("struct ArtifactRow", "src/librarian/preview/row.rs"),
    (
        "struct TestArtifactRowBuilder",
        "src/librarian/preview/row.rs",
    ),
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file below `dir`, this file excepted.
fn rust_files_below(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files_below(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && path
                .file_name()
                .is_some_and(|n| n != "catalog_boundary_tests.rs")
        {
            out.push(path);
        }
    }
}

fn definition_pattern(kind_and_name: &str) -> Regex {
    let (kind, name) = kind_and_name
        .split_once(' ')
        .expect("a MOVED entry is `<kind> <name>`");
    Regex::new(&format!(
        r"(?m)^\s*pub(\([a-z]+\))?\s+(async\s+)?{}\s+{}\b",
        regex::escape(kind),
        regex::escape(name)
    ))
    .expect("the definition pattern compiles")
}

#[test]
fn moved_items_are_defined_outside_the_catalog_directory() {
    let root = repo_root();
    let mut catalog_files = Vec::new();
    rust_files_below(&root.join("src/librarian/catalog"), &mut catalog_files);
    assert!(
        !catalog_files.is_empty(),
        "no `.rs` file found under src/librarian/catalog/: the guard would pass for nothing"
    );

    let mut failures = Vec::new();
    for (kind_and_name, destination) in MOVED {
        let pattern = definition_pattern(kind_and_name);
        for file in &catalog_files {
            let text = std::fs::read_to_string(file).expect("a catalog file reads");
            if pattern.is_match(&text) {
                failures.push(format!(
                    "`{kind_and_name}` is still defined in {}; it belongs in {destination}",
                    file.strip_prefix(&root).unwrap_or(file).display()
                ));
            }
        }
        match std::fs::read_to_string(root.join(destination)) {
            Err(e) => failures.push(format!(
                "`{kind_and_name}`: the destination {destination} does not read ({e})"
            )),
            Ok(text) => {
                let count = pattern.find_iter(&text).count();
                if count != 1 {
                    failures.push(format!(
                        "`{kind_and_name}`: {destination} holds {count} definition lines, expected 1"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The vector backend selector is `derived_vectors.rs`'s: the artifact store, which E8 deletes
/// with the catalog, defines none of it. A definition line for one of these items in
/// `artifact_store.rs` would bring the dependency back.
#[test]
fn the_vector_backend_selector_is_defined_in_derived_vectors() {
    const SELECTOR: &[&str] = &[
        "enum ArtifactBackend",
        "const BACKEND_ENV",
        "const ARTIFACT_COLLECTION_PREFIX",
        "fn artifact_collection_name",
        "const UPSERT_BATCH",
    ];
    let root = repo_root();
    let home = std::fs::read_to_string(root.join("src/librarian/derived_vectors.rs"))
        .expect("derived_vectors.rs reads");
    let store = std::fs::read_to_string(root.join("src/librarian/artifact_store.rs"))
        .expect("artifact_store.rs reads");

    let mut failures = Vec::new();
    for kind_and_name in SELECTOR {
        let pattern = definition_pattern(kind_and_name);
        let in_home = pattern.find_iter(&home).count();
        if in_home != 1 {
            failures.push(format!(
                "`{kind_and_name}`: src/librarian/derived_vectors.rs holds {in_home} definition lines, expected 1"
            ));
        }
        let in_store = pattern.find_iter(&store).count();
        if in_store != 0 {
            failures.push(format!(
                "`{kind_and_name}`: src/librarian/artifact_store.rs holds {in_store} definition lines, expected 0"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `src/librarian/text/` is the text half: it holds no database and does not reach back into
/// `catalog/`. The words `rusqlite`, `librarian::catalog` and `super::Catalog` in a file below it
/// would bring that dependency back.
#[test]
fn the_text_module_imports_nothing_from_the_catalog() {
    let root = repo_root();
    let mut text_files = Vec::new();
    rust_files_below(&root.join("src/librarian/text"), &mut text_files);
    assert!(
        !text_files.is_empty(),
        "no `.rs` file found under src/librarian/text/: the guard would pass for nothing"
    );

    let mut failures = Vec::new();
    for file in &text_files {
        let text = std::fs::read_to_string(file).expect("a text file reads");
        for (number, line) in text.lines().enumerate() {
            for word in ["rusqlite", "librarian::catalog", "super::Catalog"] {
                if line.contains(word) {
                    failures.push(format!(
                        "{}:{}: `{word}` in `{}`",
                        file.strip_prefix(&root).unwrap_or(file).display(),
                        number + 1,
                        line.trim()
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
