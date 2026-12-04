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
    // The lists of items to move were read from imports and are not final: the move rule decides.
    // An item moves when no database type is in its signature, and live code outside `catalog/`
    // and `cutover/` calls it (or a moved item does).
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
    // The restore of a section written before a failed commit.
    ("enum SectionRollback", "src/librarian/text/twin_write.rs"),
    (
        "fn restore_section_after_failed_commit",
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
    // `ChunkGrain` (no moved item takes it) stay.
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
    // The actor of an entry `log`: read from the environment, with no database in sight.
    ("fn resolve_actor", "src/tools/session_key.rs"),
    // `augmentation.rs`: the old row and its reader, beside the other raw-SQL readers of an old
    // catalog. (`row_from_sql` is not listed: `catalog/artifact.rs` defines its own.)
    (
        "struct AugmentationRow",
        "src/librarian/cutover/old_rows.rs",
    ),
    (
        "const AUGMENTATION_COLUMNS",
        "src/librarian/cutover/old_rows.rs",
    ),
    ("fn get_by_conn", "src/librarian/cutover/old_rows.rs"),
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

/// The vector backend selector is defined once, in `derived_vectors.rs`.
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

    let mut failures = Vec::new();
    for kind_and_name in SELECTOR {
        let pattern = definition_pattern(kind_and_name);
        let in_home = pattern.find_iter(&home).count();
        if in_home != 1 {
            failures.push(format!(
                "`{kind_and_name}`: src/librarian/derived_vectors.rs holds {in_home} definition lines, expected 1"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The old write side is gone: `indexer.rs` (the walk) and `artifact_store.rs` (the vector store
/// of the old catalog) do not exist, and no file under `src/librarian/` names the store trait
/// `ArtifactVectorStore`. A file or a name that comes back would bring the old write path back.
#[test]
fn the_old_write_side_files_are_gone() {
    let root = repo_root();
    let librarian = root.join("src/librarian");
    let mut failures = Vec::new();
    for gone in ["indexer.rs", "artifact_store.rs"] {
        if librarian.join(gone).exists() {
            failures.push(format!("src/librarian/{gone} exists; it is deleted"));
        }
    }

    let mut files = Vec::new();
    rust_files_below(&librarian, &mut files);
    assert!(
        !files.is_empty(),
        "no `.rs` file found under src/librarian/: the guard would pass for nothing"
    );
    for file in &files {
        let text = std::fs::read_to_string(file).expect("a librarian file reads");
        for (number, line) in text.lines().enumerate() {
            if line.contains("ArtifactVectorStore") {
                failures.push(format!(
                    "{}:{}: names `ArtifactVectorStore`",
                    file.strip_prefix(&root).unwrap_or(file).display(),
                    number + 1
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `src/librarian/text/`, `derived/chunk.rs` and `preview/row.rs` are the database-free half: they
/// hold no database and do not reach back into `catalog/`. The words `rusqlite`,
/// `librarian::catalog`, `super::Catalog` and `super::super::catalog`, or a grouped import
/// `librarian::{ .. catalog ..}`, in one of them would bring that dependency back.
#[test]
fn the_text_module_imports_nothing_from_the_catalog() {
    let root = repo_root();
    let mut text_files = Vec::new();
    rust_files_below(&root.join("src/librarian/text"), &mut text_files);
    assert!(
        !text_files.is_empty(),
        "no `.rs` file found under src/librarian/text/: the guard would pass for nothing"
    );
    // The two moved homes outside `text/` that hold no database either.
    for extra in [
        "src/librarian/derived/chunk.rs",
        "src/librarian/preview/row.rs",
    ] {
        text_files.push(root.join(extra));
    }

    let grouped_import = Regex::new(r"librarian::\{[^}]*catalog").expect("the pattern compiles");
    let mut failures = Vec::new();
    for file in &text_files {
        let text = std::fs::read_to_string(file).expect("a text file reads");
        let name = file.strip_prefix(&root).unwrap_or(file).display();
        for (number, line) in text.lines().enumerate() {
            for word in [
                "rusqlite",
                "librarian::catalog",
                "super::Catalog",
                "super::super::catalog",
            ] {
                if line.contains(word) {
                    failures.push(format!(
                        "{name}:{}: `{word}` in `{}`",
                        number + 1,
                        line.trim()
                    ));
                }
            }
        }
        // A grouped import spans lines, so it is matched on the whole text.
        for hit in grouped_import.find_iter(&text) {
            let number = text[..hit.start()].matches('\n').count() + 1;
            failures.push(format!(
                "{name}:{number}: a grouped import of `catalog` in `{}`",
                hit.as_str().replace('\n', " ")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `catalog/` re-exports nothing it moved: a `pub use` or `pub type` line there naming one of the
/// new homes would keep the old path alive and the dependency with it.
#[test]
fn the_catalog_directory_re_exports_nothing_it_moved() {
    let root = repo_root();
    let mut catalog_files = Vec::new();
    rust_files_below(&root.join("src/librarian/catalog"), &mut catalog_files);
    assert!(
        !catalog_files.is_empty(),
        "no `.rs` file found under src/librarian/catalog/: the guard would pass for nothing"
    );

    let re_export =
        Regex::new(r"^\s*pub(\([a-z]+\))?\s+(use|type)\s").expect("the pattern compiles");
    let mut failures = Vec::new();
    for file in &catalog_files {
        let text = std::fs::read_to_string(file).expect("a catalog file reads");
        for (number, line) in text.lines().enumerate() {
            if re_export.is_match(line)
                && [
                    "librarian::text",
                    "derived::chunk",
                    "preview::row",
                    "derived_vectors",
                    "session_key",
                ]
                .iter()
                .any(|home| line.contains(home))
            {
                failures.push(format!(
                    "{}:{}: `{}`",
                    file.strip_prefix(&root).unwrap_or(file).display(),
                    number + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
