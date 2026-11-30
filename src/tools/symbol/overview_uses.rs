//! The `uses` count of a single-file `symbols` overview: for each top-level symbol, how many
//! places the language server reports as using it, counted within a time budget.
//!
//! Horizon entry `2026-11-30-one-call-for-a-whole-file-question-symbols-that-carry-each`
//! (decision of 2026-11-30): the pass runs in source order until its budget is spent and cuts a
//! request in flight, because one `textDocument/references` request can last 8 to 82 s while the
//! median lasts 6 to 200 ms. A row whose count is missing is `Unknown`, never 0.

use std::path::Path;
use std::time::Duration;

use crate::lsp::ops::LspClientOps;
use crate::lsp::{SymbolInfo, SymbolKind};

/// The budget of one overview, from the horizon decision.
pub(super) const USES_BUDGET: Duration = Duration::from_secs(2);

/// What the pass knows about one top-level symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Uses {
    /// The server answered: this many places use the symbol (its own declaration excluded).
    Count(usize),
    /// No number: the budget was spent, the server answered nothing, or the request failed.
    Unknown,
    /// A row a use count does not describe (a module, an `impl` block): no field is shown.
    NotApplicable,
}

/// The outcome of one pass, one entry per input symbol, in order.
#[derive(Debug)]
pub(super) struct UsesPass {
    pub rows: Vec<Uses>,
    /// The budget ran out before every eligible row had a number.
    pub spent: bool,
}

/// Count the uses of each top-level symbol of `path` until `budget` is spent.
pub(super) async fn count_uses(
    client: &dyn LspClientOps,
    path: &Path,
    lang: &str,
    symbols: &[SymbolInfo],
    budget: Duration,
) -> UsesPass {
    let started = tokio::time::Instant::now();
    let mut rows = Vec::with_capacity(symbols.len());
    let mut spent = false;
    for sym in symbols {
        if !has_use_count(sym) {
            rows.push(Uses::NotApplicable);
            continue;
        }
        let remaining = budget.saturating_sub(started.elapsed());
        if spent || remaining.is_zero() {
            spent = true;
            rows.push(Uses::Unknown);
            continue;
        }
        let asked = tokio::time::timeout(
            remaining,
            client.references(path, sym.start_line, sym.start_col, lang),
        )
        .await;
        rows.push(match asked {
            // The request outlived the budget: cut it, and ask no further row.
            Err(_) => {
                spent = true;
                Uses::Unknown
            }
            // A failed request, or an empty answer: with `includeDeclaration` a server that has
            // resolved the symbol returns at least the declaration, so `[]` means "not answered".
            Ok(Err(_)) => Uses::Unknown,
            Ok(Ok(locations)) if locations.is_empty() => Uses::Unknown,
            Ok(Ok(locations)) => Uses::Count(uses_among(&locations, path, sym.start_line)),
        });
    }
    UsesPass { rows, spent }
}

/// Put each row's number on its JSON symbol (`uses`: a count, or `null` when unknown; a row a
/// count does not describe gets no field), and return the one line that says why a number is
/// missing, or `None` when every eligible row has one. `symbols` and `pass.rows` line up.
pub(super) fn attach_uses(symbols: &mut [serde_json::Value], pass: &UsesPass) -> Option<String> {
    let mut eligible = 0;
    let mut counted = 0;
    for (symbol, row) in symbols.iter_mut().zip(&pass.rows) {
        match row {
            Uses::Count(n) => {
                eligible += 1;
                counted += 1;
                symbol["uses"] = serde_json::json!(n);
            }
            Uses::Unknown => {
                eligible += 1;
                symbol["uses"] = serde_json::Value::Null;
            }
            Uses::NotApplicable => {}
        }
    }
    if counted == eligible {
        return None;
    }
    let reason = if pass.spent {
        format!("the {} s budget is spent", USES_BUDGET.as_secs())
    } else {
        "the language server gave no answer for the others".to_string()
    };
    Some(format!(
        "uses counted for {counted} of {eligible} symbols: {reason}"
    ))
}

/// Whether a use count describes the row: a module or an `impl` block has no uses of its own.
fn has_use_count(sym: &SymbolInfo) -> bool {
    let is_impl_block =
        sym.name == "impl" || sym.name.starts_with("impl ") || sym.name.starts_with("impl<");
    sym.kind != SymbolKind::Module && !is_impl_block
}

/// The locations of an answer that are not the symbol's own declaration. A server that ignores
/// `includeDeclaration` does not list it, and then nothing is subtracted.
fn uses_among(locations: &[lsp_types::Location], def_file: &Path, def_line: u32) -> usize {
    let def_file = crate::util::fs::strip_verbatim(def_file);
    let is_declaration = |loc: &lsp_types::Location| {
        loc.range.start.line == def_line
            && crate::fs::uri_to_path(loc.uri.as_str()).is_some_and(|p| p == *def_file)
    };
    let declarations = locations
        .iter()
        .filter(|l| is_declaration(l))
        .count()
        .min(1);
    locations.len() - declarations
}
