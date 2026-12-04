//! The live writers of the librarian (E8-1a) and the doctor's population and scope (E8-2) touch
//! no old-catalog row, and no code outside the old catalog's audit trail names that trail (E8-3).
//!
//! The code of each file in `WRITERS` and `DOCTOR_READERS` outside `#[cfg(test)]` modules may not
//! name any token of `FORBIDDEN`. No file under `src/` outside `AUDIT_TRAIL_HOLDERS`, test modules
//! included, may name a token of `AUDIT_TRAIL`.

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

/// Repo-relative paths of the doctor files that build its population and scope from the derived
/// index (E8-2 T4).
const DOCTOR_READERS: &[&str] = &[
    "src/librarian/tools/doctor/population.rs",
    "src/librarian/tools/doctor/scope.rs",
];

/// What a guarded file may not name outside its test module.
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

/// Panics naming the first file of `rels` whose live part names a token of `FORBIDDEN`.
fn assert_no_old_catalog(rels: &[&str]) {
    for rel in rels {
        let text = std::fs::read_to_string(repo_file(rel))
            .unwrap_or_else(|e| panic!("{rel} cannot be read: {e}"));
        if let Some(token) = forbidden_in(&text) {
            panic!("{rel} names `{token}` outside its test module; it touches no old catalog row");
        }
    }
}

#[test]
fn the_live_writers_touch_no_old_catalog() {
    assert_no_old_catalog(WRITERS);
}

/// The names of the old catalog's audit trail (E8-3 T1): the verb stamp, the stamp table, and the
/// trail's module and shard export.
const AUDIT_TRAIL: &[&str] = &[
    "set_audit_verb",
    "stamp_audit_verb",
    "audit_ctx",
    "audit::shard",
    "shard::export",
    "catalog::audit",
];

/// The files under `src/` that may still name the trail: the trail itself, its one reader
/// (`audit_log`), the catalog that installs it, a migration test, and this file.
const AUDIT_TRAIL_HOLDERS: &[&str] = &[
    "src/librarian/catalog/audit/",
    "src/librarian/tools/audit_log.rs",
    "src/librarian/catalog/mod.rs",
    "src/librarian/catalog/migrate_v6.rs",
    "src/librarian/writers_boundary_tests.rs",
];

/// Every file under `dir`, recursively.
fn files_under(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{} cannot be read: {e}", dir.display()));
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// No code outside the trail's holders, test modules included, names the audit trail: no verb
/// stamp, no shard export, no `catalog::audit` path.
#[test]
fn the_live_code_names_no_audit_trail() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    files_under(&root.join("src"), &mut files);
    let mut found = Vec::new();
    for file in files {
        let rel = file
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if AUDIT_TRAIL_HOLDERS.iter().any(|h| rel.starts_with(h)) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        for token in AUDIT_TRAIL {
            if text.contains(token) {
                found.push(format!("{rel}: `{token}`"));
            }
        }
    }
    assert!(
        found.is_empty(),
        "code outside the audit trail names it:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_doctor_population_and_scope_touch_no_old_catalog() {
    assert_no_old_catalog(DOCTOR_READERS);
}

#[test]
fn every_guarded_file_exists() {
    for rel in WRITERS.iter().chain(DOCTOR_READERS) {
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
