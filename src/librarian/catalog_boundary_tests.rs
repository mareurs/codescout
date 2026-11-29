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
