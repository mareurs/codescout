//! `codescout box new`: make a box from a template, or list the templates.
//!
//! Without arguments it lists the templates ([`list`]): the built-in ones and the files of
//! `.codescout/templates/`, and each file that is not a template with the reason.

use std::path::Path;

use super::templates::{self, Origin};
use crate::cli::hot_view::Outcome;

/// The usage of `codescout box new`, the answer of every spelling of its help.
pub const NEW_USAGE: &str = concat!(
    "codescout box new                                       the templates\n",
    "codescout box new <template> <key> --title \"<title>\"    make a box from a template\n",
    "  [--owner \"<who>\"]        the owner line of the readme\n",
    "  [--exit-when \"<text>\"]   a stream's end condition, in place of the template's\n",
    "  [--json]                 one JSON object\n",
    "A template is built in, or a file .codescout/templates/<name>.md of the repository.\n",
);

/// The templates, as text or as one JSON object. Always shown (exit 0): a file that is not a
/// template is named with its reason (`broken:` in text, `"broken"` in JSON) and stops nothing.
pub fn list(root: &Path, json: bool) -> Outcome {
    let loaded = templates::load(root);
    let stdout = if json {
        let list: Vec<_> = loaded
            .templates
            .iter()
            .map(|t| {
                serde_json::json!({
                    "name": t.name,
                    "lifetime": t.lifetime.name(),
                    "singleton": t.singleton,
                    "summary": t.summary,
                    "origin": origin_name(t.origin),
                })
            })
            .collect();
        let broken: Vec<_> = loaded
            .broken
            .iter()
            .map(|(file, reason)| serde_json::json!({"file": file, "reason": reason}))
            .collect();
        format!(
            "{}\n",
            serde_json::json!({"shown": true, "templates": list, "broken": broken})
        )
    } else {
        // The lifetime column also says where a template comes from and whether it is a singleton.
        let cells: Vec<String> = loaded
            .templates
            .iter()
            .map(|t| {
                let mut cell = t.lifetime.name().to_string();
                if t.origin == Origin::Repo {
                    cell.push_str(" (repo)");
                }
                if t.singleton {
                    cell.push_str(" one per repository");
                }
                cell
            })
            .collect();
        let name_w = loaded
            .templates
            .iter()
            .map(|t| t.name.len())
            .max()
            .unwrap_or(0);
        let cell_w = cells.iter().map(String::len).max().unwrap_or(0);
        let mut out =
            String::from("templates   (codescout box new <template> <key> --title \"<title>\")\n");
        for (t, cell) in loaded.templates.iter().zip(&cells) {
            out.push_str(&format!(
                "  {:<name_w$}   {cell:<cell_w$}   {}\n",
                t.name, t.summary
            ));
        }
        for (file, reason) in &loaded.broken {
            out.push_str(&format!("broken: {file}: {reason}\n"));
        }
        out
    };
    Outcome { code: 0, stdout }
}

fn origin_name(origin: Origin) -> &'static str {
    match origin {
        Origin::Builtin => "builtin",
        Origin::Repo => "repo",
    }
}
