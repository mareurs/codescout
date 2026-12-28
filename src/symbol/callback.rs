//! Functions passed to a call, such as the arrow in `test("adds", () => {})`.
//!
//! `typescript-language-server` lists one under a name it makes up, `test("adds") callback`,
//! with the function's own range. No source line holds that name, so its position is checked by
//! building the same name from a parse of the current bytes.

use crate::error::RecoverableError;
use crate::symbol_model::SymbolInfo;
use std::path::Path;
use tree_sitter::Node;

/// TypeScript's `maxLength` for a navigation item name, in UTF-16 units.
// cap-class: NOT_A_CAP — repeats the server's own cut so that a rebuilt name equals the name it sent; the name is only compared, never returned
const MAX_NAME_UNITS: usize = 150;

/// True for a name the TypeScript server can only have made up: a JS or TS identifier holds no
/// space.
pub(crate) fn is_callback_symbol(sym: &SymbolInfo) -> bool {
    sym.name.ends_with(" callback")
        && crate::ast::detect_language(&sym.file)
            .is_some_and(|lang| crate::ast::language_family(lang) == "typescript")
}

/// Accept `sym` only when the lines it names are, in `lines`, one whole call statement holding
/// the only function that answers to its name.
///
/// Every `edit_code` write replaces whole lines, so all four must hold:
/// 1. a function with this made-up name starts and ends on the symbol's lines;
/// 2. its call is an expression statement of the file, a block or a `case`, and that statement
///    is exactly those lines;
/// 3. no other function in the file has the same name under the same enclosing callbacks;
/// 4. the enclosing callbacks are the ones in the symbol's `name_path`.
///
/// A failure of 1 or 4 is what a stale position looks like. 2 and 3 are not staleness, and
/// their messages say so.
pub(crate) fn validate_callback_position(sym: &SymbolInfo, lines: &[&str]) -> anyhow::Result<()> {
    let (start, end) = (sym.start_line as usize, sym.end_line as usize);
    let stale = || {
        RecoverableError::with_hint(
            format!(
                "symbol '{}' expected on lines {}-{} but the file has no such callback there — \
                 LSP positions are likely stale after a prior edit",
                sym.name,
                start + 1,
                end + 1,
            ),
            "Call symbols(path) to refresh, then retry the operation.",
        )
    };

    let source = lines.join("\n");
    let tree = parse(&sym.file, &source).ok_or_else(stale)?;

    let functions = call_argument_functions(tree.root_node(), &source);
    let here = functions.iter().find(|(node, name)| {
        node.start_position().row == start && node.end_position().row == end && *name == sym.name
    });
    let Some(&(function, _)) = here else {
        return Err(stale().into());
    };

    let path = callback_path(function, &source);
    let namesakes = functions
        .iter()
        .filter(|(node, name)| *name == sym.name && callback_path(*node, &source) == path)
        .count();
    if namesakes > 1 {
        return Err(RecoverableError::with_hint(
            format!(
                "{namesakes} callbacks in this file are named '{}', so a stale position cannot \
                 be told from a current one",
                sym.name,
            ),
            "Use edit_file, or give the calls different names.",
        )
        .into());
    }
    if !name_path_holds(&sym.name_path, &path) {
        return Err(stale().into());
    }

    let is_whole = call_statement(function).is_some_and(|statement| {
        let (from, to) = (statement.start_position(), statement.end_position());
        let after = lines.get(to.row).and_then(|line| line.get(to.column..));
        !statement.has_error()
            && from.row == start
            && to.row == end
            && lines[start]
                .get(..from.column)
                .is_some_and(|before| before.trim().is_empty())
            && after.is_some_and(|rest| {
                let rest = rest.trim_start();
                rest.is_empty() || rest.starts_with("//")
            })
    });
    if !is_whole {
        return Err(RecoverableError::with_hint(
            format!(
                "lines {}-{} of '{}' are not one whole call statement, so a line edit would cut \
                 the code around them",
                start + 1,
                end + 1,
                sym.name,
            ),
            "Use edit_file, or edit_code on the enclosing symbol.",
        )
        .into());
    }
    Ok(())
}

/// `source` parsed with the grammar of `path`.
fn parse(path: &Path, source: &str) -> Option<tree_sitter::Tree> {
    // The TSX grammar also reads the JSX that a `.js` file may hold.
    let grammar = match crate::ast::detect_language(path) {
        Some("typescript") => "typescript",
        _ => "tsx",
    };
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::ast::get_ts_language(grammar)?)
        .ok()?;
    parser.parse(source, None)
}

/// True when `body` holds one function and nothing else. The lines of a callback symbol hold
/// the whole call, so replacing them with such a body deletes the call.
pub(crate) fn is_bare_function(path: &Path, body: &str) -> bool {
    let Some(tree) = parse(path, body) else {
        return false;
    };
    let mut node = tree.root_node();
    while let "program" | "expression_statement" | "parenthesized_expression" = node.kind() {
        let mut cursor = node.walk();
        let mut items = node
            .named_children(&mut cursor)
            .filter(|n| !matches!(n.kind(), "comment" | "empty_statement"));
        let (Some(only), None) = (items.next(), items.next()) else {
            return false;
        };
        node = only;
    }
    node.kind().contains("function")
}

/// Every function in the tree that the server would name `… callback`, with that name.
fn call_argument_functions<'a>(root: Node<'a>, source: &str) -> Vec<(Node<'a>, String)> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if let Some(name) = callback_name(node, source) {
            found.push((node, name));
        }
        let mut cursor = node.walk();
        pending.extend(node.named_children(&mut cursor));
    }
    found
}

/// The name TypeScript's `getFunctionOrClassName` gives `node`, when it is a nameless function
/// passed straight to a call: `<callee>(<string arguments>) callback`.
fn callback_name(node: Node, source: &str) -> Option<String> {
    if !matches!(
        node.kind(),
        "arrow_function" | "function_expression" | "generator_function"
    ) || node.child_by_field_name("name").is_some()
    {
        return None;
    }
    let arguments = node.parent().filter(|p| p.kind() == "arguments")?;
    let call = arguments
        .parent()
        .filter(|p| p.kind() == "call_expression")?;
    let callee = clean_name(&callee_name(call.child_by_field_name("function")?, source)?);
    if callee.encode_utf16().count() > MAX_NAME_UNITS {
        return Some(format!("{callee} callback"));
    }
    let mut cursor = arguments.walk();
    let strings: Vec<&str> = arguments
        .named_children(&mut cursor)
        .filter(|a| matches!(a.kind(), "string" | "template_string"))
        .map(|a| &source[a.byte_range()])
        .collect();
    Some(format!(
        "{callee}({}) callback",
        clean_name(&strings.join(", "))
    ))
}

/// `a` or `a.b.c`; of `f().b`, only `b`.
fn callee_name(node: Node, source: &str) -> Option<String> {
    match node.kind() {
        "identifier" => Some(source[node.byte_range()].to_string()),
        "member_expression" => {
            let right = &source[node.child_by_field_name("property")?.byte_range()];
            let left = node
                .child_by_field_name("object")
                .and_then(|object| callee_name(object, source));
            Some(match left {
                Some(left) => format!("{left}.{right}"),
                None => right.to_string(),
            })
        }
        _ => None,
    }
}

/// TypeScript's `cleanText`: cut at the maximum length, then drop line breaks.
fn clean_name(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut name = if units.len() > MAX_NAME_UNITS {
        format!("{}...", String::from_utf16_lossy(&units[..MAX_NAME_UNITS]))
    } else {
        text.to_string()
    };
    for line_break in ["\r\n", "\n", "\r", "\u{2028}", "\u{2029}"] {
        name = name
            .replace(&format!("\\{line_break}"), "")
            .replace(line_break, "");
    }
    name
}

/// The names of the callbacks around `function`, outermost first, then its own.
fn callback_path(function: Node, source: &str) -> Vec<String> {
    let mut path: Vec<String> = std::iter::successors(Some(function), |node| node.parent())
        .filter_map(|node| callback_name(node, source))
        .collect();
    path.reverse();
    path
}

/// True when the callbacks in `name_path` are those of `path`. Its other segments (a class, a
/// method, a `const`) are not compared.
fn name_path_holds(name_path: &str, path: &[String]) -> bool {
    let Some((own, ancestors)) = path.split_last() else {
        return false;
    };
    let Some(mut rest) = name_path.strip_suffix(own.as_str()) else {
        return false;
    };
    // A test name may hold `/`, even ` callback/`, so whole names are matched, not segments.
    let in_ancestors: usize = ancestors
        .iter()
        .map(|a| format!("{a}/").matches(" callback/").count())
        .sum();
    if rest.matches(" callback/").count() != in_ancestors {
        return false;
    }
    ancestors.iter().all(|ancestor| {
        let segment = format!("{ancestor}/");
        match rest.find(&segment) {
            Some(at) => {
                rest = &rest[at + segment.len()..];
                true
            }
            None => false,
        }
    })
}

/// The expression statement that `function`'s call makes up, through `await`, a method chain or
/// a wrapping call. `None` when anything else sits between, such as a declaration or an outer
/// function.
fn call_statement(function: Node) -> Option<Node> {
    let mut node = function.parent()?;
    loop {
        node = node.parent()?;
        match node.kind() {
            // A braceless body (`for (…)` then `test(…)`) is a statement too, but its lines
            // cannot be edited without the header.
            "expression_statement" => {
                return node
                    .parent()
                    .is_some_and(|p| {
                        matches!(
                            p.kind(),
                            "program" | "statement_block" | "switch_case" | "switch_default"
                        )
                    })
                    .then_some(node)
            }
            "call_expression" | "arguments" | "await_expression" | "member_expression" => {}
            _ => return None,
        }
    }
}
