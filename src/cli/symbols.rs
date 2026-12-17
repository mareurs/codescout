//! `codescout symbols [--json] <path>`: offline tree-sitter symbol outline for a single file.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use serde_json::{json, Value};

use crate::symbol_model::SymbolInfo;
use crate::util::fs::to_forward_slash;

/// The `schema_version` of `codescout symbols --json`.
pub const SYMBOLS_SCHEMA_VERSION: u64 = 1;

#[derive(Debug, Clone, Args)]
pub struct SymbolsArgs {
    /// Emit structured JSON output
    #[arg(long)]
    pub json: bool,

    /// Maximum number of symbols to include (omitted or 0 means unlimited)
    #[arg(long)]
    pub limit: Option<usize>,

    /// Source file path to outline
    pub path: PathBuf,
}

fn flatten_symbols(items: &[SymbolInfo], out: &mut Vec<Value>) {
    for sym in items {
        let name = if sym.name_path.is_empty() {
            sym.name.as_str()
        } else {
            sym.name_path.as_str()
        };
        let kind = serde_json::to_value(&sym.kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "unknown".to_string());
        out.push(json!({
            "kind": kind,
            "name": name,
            "line": sym.start_line + 1,
            "end_line": sym.end_line + 1,
        }));
        if !sym.children.is_empty() {
            flatten_symbols(&sym.children, out);
        }
    }
}

/// Build the versioned JSON payload for `codescout symbols --json <path>`.
pub fn build_symbols_json(path: &std::path::Path, limit: Option<usize>) -> Result<Value> {
    let raw = crate::ast::extract_symbols(path)?;
    let mut flat = Vec::new();
    flatten_symbols(&raw, &mut flat);
    let truncated = match limit {
        Some(n) if n > 0 && flat.len() > n => {
            flat.truncate(n);
            true
        }
        _ => false,
    };
    Ok(json!({
        "schema_version": SYMBOLS_SCHEMA_VERSION,
        "file": to_forward_slash(path),
        "symbols": flat,
        "truncated": truncated,
    }))
}

pub fn run(args: SymbolsArgs) -> Result<()> {
    let payload = build_symbols_json(&args.path, args.limit)?;
    if args.json {
        println!("{payload}");
    } else {
        let file = payload["file"].as_str().unwrap_or_default();
        let syms = payload["symbols"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        println!("{file} — {} symbols", syms.len());
        for s in syms {
            let kind = s["kind"].as_str().unwrap_or("unknown");
            let name = s["name"].as_str().unwrap_or("");
            let line = s["line"].as_u64().unwrap_or(0);
            let end_line = s["end_line"].as_u64().unwrap_or(line);
            println!("  {kind:<12} {name}  L{line}-{end_line}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys_of(v: &Value) -> Vec<String> {
        let mut keys: Vec<String> = v
            .as_object()
            .expect("JSON object")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn symbols_json_pins_schema_version_and_keys() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.rs");
        std::fs::write(
            &file,
            "pub struct Alpha { pub x: i32 }\n\npub fn beta() -> i32 { 1 }\n",
        )
        .unwrap();

        let out = build_symbols_json(&file, None).unwrap();
        assert_eq!(out["schema_version"], SYMBOLS_SCHEMA_VERSION);
        assert_eq!(
            keys_of(&out),
            ["file", "schema_version", "symbols", "truncated"]
        );
        assert_eq!(out["truncated"], false);
        let syms = out["symbols"].as_array().unwrap();
        assert!(syms.len() >= 2, "{out}");
        for sym in syms {
            assert_eq!(keys_of(sym), ["end_line", "kind", "line", "name"]);
            assert!(sym["line"].as_u64().unwrap() >= 1);
            assert!(sym["end_line"].as_u64().unwrap() >= sym["line"].as_u64().unwrap());
        }

        let capped = build_symbols_json(&file, Some(1)).unwrap();
        assert_eq!(capped["truncated"], true);
        assert_eq!(capped["symbols"].as_array().unwrap().len(), 1);
    }
}
