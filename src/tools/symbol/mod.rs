//! Symbol-level tools backed by the LSP client.

pub mod call_edges;
mod call_graph;
mod callers_check;

mod display;
mod edit_code;
mod list_overview;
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

pub use call_graph::CallGraph;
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
) -> Result<&'static str, crate::tools::RecoverableError> {
    if let Some(lang) = crate::ast::detect_language(full_path) {
        return Ok(lang);
    }
    let message = format!("unsupported language: {rel_path}");
    let hint = if full_path.is_dir() {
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
    Err(crate::tools::RecoverableError::with_hint(message, hint))
}
