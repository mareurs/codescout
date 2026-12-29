//! Symbol-level tools backed by the LSP client.

pub mod call_edges;
mod callers_check;

mod display;
mod edit_code;
mod list_overview;
mod overview_uses;
mod references;
pub(crate) mod references_page;
mod scan_budget;
mod symbol_at;
mod symbols;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod kotlin_lsp_tests;

#[cfg(test)]
mod route_path_tests;

#[cfg(test)]
mod sweep_root_tests;

#[cfg(test)]
mod worktree_routing_tests;

#[cfg(test)]
mod references_settle_tests;

#[cfg(test)]
mod references_page_tests;

#[cfg(test)]
mod overview_uses_tests;

pub(crate) use edit_code::validate_rename_target;
pub use edit_code::EditCode;
pub use references::References;
pub use symbol_at::SymbolAt;
pub use symbols::Symbols;

/// The language of a source file the position tools can serve, or the recoverable error that
/// says what to do instead: a directory goes to `symbols` / `grep`, a non-source file is told
/// its extension is unsupported.
pub(crate) fn source_language_of(
    full_path: &std::path::Path,
    rel_path: &str,
) -> Result<&'static str, crate::error::RecoverableError> {
    // A directory is never a source file, even one named `foo.rs`: the extension alone would
    // send it on to the language server.
    let is_dir = full_path.is_dir();
    if !is_dir {
        if let Some(lang) = crate::ast::detect_language(full_path) {
            return Ok(lang);
        }
    }
    let message = format!("unsupported language: {rel_path}");
    let hint = if is_dir {
        "this tool needs a source file, not a directory; use symbols(path=<dir>) or grep for a directory"
            .to_string()
    } else {
        match full_path.extension().and_then(|e| e.to_str()) {
            Some(ext) => {
                format!("no language for .{ext}; source files such as .rs, .py, .ts, .go work")
            }
            None => "no file extension; source files such as .rs, .py, .ts, .go work".to_string(),
        }
    };
    Err(crate::error::RecoverableError::with_hint(message, hint))
}

#[cfg(test)]
mod source_language_tests {
    use super::source_language_of;

    #[test]
    fn a_directory_named_like_a_source_file_is_refused_as_a_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("foo.rs");
        std::fs::create_dir(&dir).unwrap();
        let err = source_language_of(&dir, "foo.rs").unwrap_err();
        assert!(err.message.contains("unsupported language: foo.rs"));
        assert!(err.hint().unwrap().contains("not a directory"));

        let file = tmp.path().join("bar.rs");
        std::fs::write(&file, "fn main() {}").unwrap();
        assert_eq!(source_language_of(&file, "bar.rs").unwrap(), "rust");
    }
}
