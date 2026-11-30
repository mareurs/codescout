//! The live writers of the librarian (E8-1a) touch no old-catalog row.
//!
//! `WRITERS` lists the writer files of the slice. A file leaves `EXEMPT` when its writer no
//! longer reads or writes the old catalog; from then on its code outside `#[cfg(test)]` modules
//! may not name any token of `FORBIDDEN`.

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
    "catalog::",
    ".catalog",
    "Catalog",
];

fn repo_file(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// `text` without its test modules: each `#[cfg(test)]` that is followed by a `mod` with a body
/// is cut, by its brace span only, so code after it is still scanned. A `#[cfg(test)]` on anything
/// else (a seam such as a `thread_local!`, a statement, or a bodiless `mod x;`) is live code around
/// it, so the scan goes on past it.
fn live_part(text: &str) -> String {
    const MARK: &str = "#[cfg(test)]";
    let mut live = String::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(MARK).map(|i| i + from) {
        let after = at + MARK.len();
        match test_module_len(&text[after..]) {
            Some(len) => {
                live.push_str(&text[from..at]);
                from = after + len;
            }
            None => {
                live.push_str(&text[from..after]);
                from = after;
            }
        }
    }
    live.push_str(&text[from..]);
    live
}

/// The length of the module `after` (the text after a `#[cfg(test)]`) opens, up to and including
/// its closing brace: `mod`, `pub mod` or a restricted `pub(crate) mod`, then a name and a `{`.
/// `None` for anything else, a bodiless `mod name;` included. Braces are counted; an unclosed
/// body runs to the end of the text.
fn test_module_len(after: &str) -> Option<usize> {
    let after_ws = after.trim_start();
    let rest = after_ws.strip_prefix("pub").map_or(after_ws, |rest| {
        let rest = rest.trim_start();
        match rest.strip_prefix('(').and_then(|r| r.split_once(')')) {
            Some((_, tail)) => tail.trim_start(),
            None => rest,
        }
    });
    let rest = rest.strip_prefix("mod ")?.trim_start();
    let rest = rest.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
    let rest = rest.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    let body_at = after.len() - rest.len();
    let mut depth = 0usize;
    for (i, c) in rest.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(body_at + i + 1);
                }
            }
            _ => {}
        }
    }
    Some(after.len())
}

/// The first token of `FORBIDDEN` that the live part of `text` names.
fn forbidden_in(text: &str) -> Option<&'static str> {
    let live = live_part(text);
    FORBIDDEN
        .iter()
        .copied()
        .find(|token| live.contains(*token))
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

/// A bodiless `#[cfg(test)] mod x;` declares a module in another file and cuts nothing: the code
/// after it is live. Red under the rule that cut at the first `#[cfg(test)]` followed by `mod`.
#[test]
fn a_bodiless_test_module_declaration_cuts_nothing() {
    let bodiless = "#[cfg(test)]\nmod tests;\nfn live() { ctx.catalog.lock(); }\n";
    assert_eq!(forbidden_in(bodiless), Some("ctx.catalog"));
    let pub_bodiless = "#[cfg(test)]\npub(crate) mod t;\nfn live() { old_row::x(); }\n";
    assert_eq!(forbidden_in(pub_bodiless), Some("old_row::"));
}

/// Only the brace span of a test module is cut: code after it is scanned. Red under the rule that
/// returned everything before the module and dropped the rest.
#[test]
fn code_after_an_inline_test_module_is_scanned() {
    let after = "#[cfg(test)]\nmod tests {\n    fn t() { let _ = 1; }\n}\nfn live() { ensure_old_row(); }\n";
    assert_eq!(forbidden_in(after), Some("ensure_old_row"));
    let nested =
        "#[cfg(test)]\nmod tests {\n    mod inner { fn t() { Catalog::x(); } }\n}\nfn live() {}\n";
    assert_eq!(forbidden_in(nested), None);
    let two = "#[cfg(test)]\nmod a { fn t() { Catalog::x(); } }\nfn live() {}\n#[cfg(test)]\nmod b { fn t() { Catalog::y(); } }\n";
    assert_eq!(forbidden_in(two), None);
}

/// The catalog types and paths a converted writer may not name, beyond the old-row helpers.
#[test]
fn the_catalog_tokens_are_forbidden() {
    for live in [
        "fn f(c: &Catalog) {}",
        "use crate::librarian::catalog::artifact;",
        "fn f() { artifact::get(); catalog::x(); }",
        "fn f(ctx: &C) { ctx.catalog.lock(); }",
        "fn f(x: S) { x.catalog.y(); }",
    ] {
        assert!(forbidden_in(live).is_some(), "{live}");
    }
}
