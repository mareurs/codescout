//! Language-agnostic symbol types.
//!
//! The model both symbol backends produce: the language servers (`crate::lsp`, which maps
//! LSP kinds onto [`SymbolKind`]) and tree-sitter (`crate::ast`). A leaf of the crate.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A symbol found in the codebase.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolInfo {
    /// Symbol name (e.g. "MyStruct", "my_function")
    pub name: String,
    /// Fully qualified name path (e.g. "MyModule/MyStruct/my_method")
    pub name_path: String,
    pub kind: SymbolKind,
    pub file: PathBuf,
    /// 0-indexed start line (from LSP selectionRange — points to the symbol name).
    pub start_line: u32,
    /// 0-indexed end line
    pub end_line: u32,
    /// Full declaration start line (from LSP range.start — includes attributes, doc
    /// comments, decorators). `None` when the source doesn't distinguish selection
    /// vs full range (tree-sitter, workspace/symbol), meaning `start_line` already
    /// covers the full declaration.
    #[serde(default)]
    pub range_start_line: Option<u32>,
    /// 0-indexed start column
    pub start_col: u32,
    /// Children symbols (e.g. methods of a class)
    pub children: Vec<SymbolInfo>,
    /// LSP DocumentSymbol.detail — function signature or type annotation.
    /// None when the LSP does not provide it (tree-sitter fallback, flat
    /// SymbolInformation path, or symbols with no natural signature like structs).
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    File,
    Module,
    Namespace,
    Package,
    Class,
    Method,
    Property,
    Field,
    Constructor,
    Enum,
    Interface,
    Function,
    Variable,
    Constant,
    String,
    Number,
    Boolean,
    Array,
    Object,
    Key,
    Null,
    EnumMember,
    Struct,
    Event,
    Operator,
    TypeParameter,
    Unknown,
}
