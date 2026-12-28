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

const TEST_MODIFIERS: &[&str] = &[
    "skip",
    "only",
    "todo",
    "each",
    "concurrent",
    "sequential",
    "fails",
    "fixme",
    "slow",
    "extend",
];

/// Strip trailing test-runner modifiers (`.skip`, `.only`, `.todo`, `.each`, …) from a callee
/// chain while keeping at least the root segment (`["test", "skip"]` → `["test"]`,
/// `["t", "test", "only"]` → `["t", "test"]`, `["t", "equal"]` → `["t", "equal"]`).
fn strip_test_modifiers(mut chain: Vec<&str>) -> Vec<&str> {
    while chain.len() > 1 && chain.last().is_some_and(|m| TEST_MODIFIERS.contains(m)) {
        chain.pop();
    }
    chain
}

fn same_test_runner_family(a: &str, b: &str) -> bool {
    const FAMILIES: &[&[&str]] = &[
        &["test", "it", "specify"],
        &["describe", "context", "suite"],
        &[
            "beforeEach",
            "afterEach",
            "beforeAll",
            "afterAll",
            "before",
            "after",
        ],
    ];
    FAMILIES
        .iter()
        .any(|fam| fam.contains(&a) && fam.contains(&b))
}

fn callee_chains_match(sym_base: &[&str], call_base: &[&str]) -> bool {
    if sym_base.is_empty() || call_base.is_empty() {
        return false;
    }
    if sym_base == call_base {
        return true;
    }
    sym_base.len() == 1
        && call_base.len() == 1
        && same_test_runner_family(sym_base[0], call_base[0])
}

/// True when `body` holds at least one top-level call statement whose base callee chain (after
/// stripping test-runner modifiers such as `.skip`, `.only`, `.todo`, `.each`) matches the
/// callback symbol's own base callee chain — or swaps between single-identifier siblings in the
/// same test-runner family (`test`/`it`/`specify`, `describe`/`context`/`suite`, or lifecycle
/// hooks).
///
/// The lines of a callback symbol hold the whole call, so replacing them with inner statements
/// (`expect(() => parse("")).toThrow();`, `arr.map(() => 1);`, `t.equal(1, 1);`, `setup();`)
/// or a bare function deletes the call and is refused.
pub(crate) fn has_callback_call_statement(path: &Path, body: &str, sym_name: &str) -> bool {
    let Some(tree) = parse(path, body) else {
        return false;
    };
    let raw_sym_callee = sym_name
        .split(['(', ' '])
        .next()
        .unwrap_or_default()
        .trim_end_matches("...");
    let sym_base = strip_test_modifiers(
        raw_sym_callee
            .split('.')
            .filter(|s| !s.is_empty())
            .collect(),
    );
    if sym_base.is_empty() {
        return false;
    }
    let root = tree.root_node();
    let mut cursor = root.walk();
    for stmt in root.named_children(&mut cursor) {
        if stmt.kind() != "expression_statement" {
            continue;
        }
        let mut expr = stmt;
        let mut ok = true;
        while let "expression_statement" | "parenthesized_expression" | "await_expression" =
            expr.kind()
        {
            let mut c = expr.walk();
            let mut items = expr
                .named_children(&mut c)
                .filter(|n| !matches!(n.kind(), "comment" | "empty_statement"));
            let (Some(only), None) = (items.next(), items.next()) else {
                ok = false;
                break;
            };
            expr = only;
        }
        if ok
            && expr.kind() == "call_expression"
            && call_matches_sym_callee(expr, body, &sym_base, false)
        {
            return true;
        }
    }
    false
}

fn unwrap_value_expr(mut node: Node) -> Node {
    while let "parenthesized_expression"
    | "as_expression"
    | "satisfies_expression"
    | "non_null_expression"
    | "type_assertion" = node.kind()
    {
        let next = if node.kind() == "type_assertion" {
            node.child_by_field_name("expression")
        } else {
            let mut c = node.walk();
            let mut found = None;
            for child in node.named_children(&mut c) {
                if child.kind() != "comment" {
                    found = Some(child);
                    break;
                }
            }
            found
        };
        let Some(inner) = next else { break };
        node = inner;
    }
    node
}

fn call_has_direct_function_arg(call: Node) -> bool {
    let Some(args) = call.child_by_field_name("arguments") else {
        return false;
    };
    let mut c = args.walk();
    for arg in args.named_children(&mut c) {
        let arg = unwrap_value_expr(arg);
        if matches!(
            arg.kind(),
            "arrow_function" | "function_expression" | "generator_function"
        ) {
            return true;
        }
    }
    false
}

/// True when `call`, an inner call in its callee chain (e.g. `test("a", () => {}).timeout(5000)`
/// or `test.each([1, 2])("n=%i", (n) => {})`), or a direct call-expression argument (e.g.
/// `app.get("/x", auth(async (req) => {}))`) has a base callee chain matching `sym_base`.
///
/// When reached via argument descent (`via_arg`) or when the callee dropped an unnamed receiver
/// object (`object_dropped`, e.g. `/ok/.test(out)` or `new RegExp(s).test(out)`), requires the
/// matched call itself to pass an inline function argument. Does not descend into arguments after
/// stepping through a member chain (so `expect(test("a", () => {})).toBe(1)` is refused), and
/// never descends into function bodies.
fn call_matches_sym_callee(mut call: Node, source: &str, sym_base: &[&str], via_arg: bool) -> bool {
    let mut stepped_member = false;
    loop {
        if let Some(func) = call.child_by_field_name("function") {
            let func = unwrap_value_expr(func);
            if let Some((name, object_dropped)) = callee_name_with_drop(func, source) {
                let base =
                    strip_test_modifiers(name.split('.').filter(|s| !s.is_empty()).collect());
                let matched = callee_chains_match(sym_base, &base)
                    && (!(via_arg || object_dropped) || call_has_direct_function_arg(call));
                if matched {
                    return true;
                }
            }
            if !stepped_member {
                if let Some(args) = call.child_by_field_name("arguments") {
                    let mut c = args.walk();
                    for arg in args.named_children(&mut c) {
                        let arg = unwrap_value_expr(arg);
                        if arg.kind() == "call_expression"
                            && call_matches_sym_callee(arg, source, sym_base, true)
                        {
                            return true;
                        }
                    }
                }
            }
            match func.kind() {
                "call_expression" => {
                    call = func;
                    continue;
                }
                "member_expression" => {
                    if let Some(obj) = func.child_by_field_name("object") {
                        let obj = unwrap_value_expr(obj);
                        if obj.kind() == "call_expression" {
                            call = obj;
                            stepped_member = true;
                            continue;
                        }
                    }
                }
                _ => {}
            }
        }
        return false;
    }
}

/// Resolve the AST end line (0-indexed, inclusive) of a non-callback JS/TS declaration `sym`
/// in `source`, for range repair / replace / remove (returns the binding or declaration's own
/// end line, never widening a destructured binding or non-sole declarator to the whole statement).
pub(crate) fn find_js_ts_own_end_line(sym: &SymbolInfo, source: &str) -> Option<u32> {
    find_js_ts_end_line(sym, source, false)
}

/// Strict variant for `edit_code(insert, position="after")`: resolves the end line only when
/// splicing a new line at `end_line + 1` lands in the same statement list or member body without
/// cutting trailing code on that line.
///
/// Refuses (`None`):
/// - declarations not directly in a statement list (`for (let i = 0; ...)` header, braceless
///   `if`/`for` body, or function/class expression inside call arguments);
/// - non-last declarators of a multi-declarator `const a = 1, b = ...;` statement;
/// - single-line blocks or statements with trailing code on their end line
///   (`test("t", () => { const sum = 1; });`, `if (x) { const y = 1; }`).
pub(crate) fn find_js_ts_insert_after_end_line(sym: &SymbolInfo, source: &str) -> Option<u32> {
    find_js_ts_end_line(sym, source, true)
}

fn find_js_ts_end_line(sym: &SymbolInfo, source: &str, strict_insert_after: bool) -> Option<u32> {
    let tree = parse(&sym.file, source)?;
    let lines: Vec<&str> = source.lines().collect();
    let mut decls = Vec::new();
    let mut callbacks = Vec::new();
    collect_js_ts_decls(tree.root_node(), source, &lines, &mut callbacks, &mut decls);

    let matches: Vec<&JsTsDecl> = decls
        .iter()
        .filter(|d| {
            !(d.is_object_pair
                && matches!(
                    sym.kind,
                    crate::symbol_model::SymbolKind::Constant
                        | crate::symbol_model::SymbolKind::Variable
                ))
                && decl_name_matches(&d.name, &sym.name)
                && enclosing_callbacks_match(&sym.name_path, &sym.name, &d.enclosing_callbacks)
        })
        .collect();

    if matches.is_empty() {
        return None;
    }

    let exact: Vec<&JsTsDecl> = matches
        .iter()
        .copied()
        .filter(|d| d.name_start_line == sym.start_line || d.decl_start_line == sym.start_line)
        .collect();
    if !exact.is_empty() {
        if let Some(end) = unique_end_line(&exact, strict_insert_after) {
            return Some(end);
        }
        let col_exact: Vec<&JsTsDecl> = exact
            .iter()
            .copied()
            .filter(|d| d.name_start_col == sym.start_col)
            .collect();
        return unique_end_line(&col_exact, strict_insert_after);
    }

    let near: Vec<&JsTsDecl> = matches
        .iter()
        .copied()
        .filter(|d| {
            d.name_start_line.abs_diff(sym.start_line) <= 1
                || d.decl_start_line.abs_diff(sym.start_line) <= 1
        })
        .collect();
    unique_end_line(&near, strict_insert_after)
}

struct JsTsDecl {
    name: String,
    decl_start_line: u32,
    name_start_line: u32,
    name_start_col: u32,
    /// Binding/declaration's own end line (used by `repair_symbol_range`, `replace`, `remove`).
    own_end_line: u32,
    /// Safe statement/member end line for `insert after`, or `None` when splicing at `row + 1`
    /// would land in the wrong scope or cut trailing code on that line.
    insert_after_end_line: Option<u32>,
    /// True for an object-literal `pair` (`{ key: val }`), which can never be a `Constant` or
    /// `Variable` binding (prevents `{ a: 1 }` on the RHS of `const { a } = { a: 1 };` from
    /// colliding with the destructured `const` binding on the same line).
    is_object_pair: bool,
    enclosing_callbacks: Vec<String>,
}

fn decl_name_matches(ast_name: &str, sym_name: &str) -> bool {
    ast_name == sym_name || ast_name.trim_matches(['"', '\'']) == sym_name
}

fn unique_end_line(candidates: &[&JsTsDecl], strict_insert_after: bool) -> Option<u32> {
    if candidates.is_empty() {
        return None;
    }
    if strict_insert_after {
        let first = candidates[0].insert_after_end_line?;
        candidates
            .iter()
            .all(|c| c.insert_after_end_line == Some(first))
            .then_some(first)
    } else {
        let first = candidates[0].own_end_line;
        candidates
            .iter()
            .all(|c| c.own_end_line == first)
            .then_some(first)
    }
}

/// True when `rest` (the slice of a line after a node's end column) contains only whitespace and
/// comments (`// ...` or complete `/* ... */` blocks).
fn trailing_is_trivia(mut rest: &str) -> bool {
    loop {
        rest = rest.trim_start();
        if rest.is_empty() || rest.starts_with("//") {
            return true;
        }
        if let Some(after_open) = rest.strip_prefix("/*") {
            let Some(close) = after_open.find("*/") else {
                return false;
            };
            rest = &after_open[close + 2..];
            continue;
        }
        return false;
    }
}

/// True when nothing other than whitespace/comments follows `node` on its last line.
/// When `allow_member_delim` is true, permits a single `,` or `;` delimiter after a class,
/// interface, enum, or object member before the trivia check.
fn line_ends_cleanly_after(node: Node, lines: &[&str], allow_member_delim: bool) -> bool {
    let end = node.end_position();
    let Some(mut rest) = lines.get(end.row).and_then(|line| line.get(end.column..)) else {
        return false;
    };
    if allow_member_delim {
        let trimmed = rest.trim_start();
        if let Some(after) = trimmed
            .strip_prefix(',')
            .or_else(|| trimmed.strip_prefix(';'))
        {
            rest = after;
        }
    }
    trailing_is_trivia(rest)
}

/// Enclosing statement node for a JS/TS declaration when it sits directly in a statement list
/// (`program`, `statement_block`, `switch_case`, `switch_default`, or `module_body`) and its end
/// line has no trailing code. Returns the statement's end line if safe for `insert after`.
fn statement_insert_after_end_line(node: Node, lines: &[&str]) -> Option<u32> {
    let mut stmt = node;
    loop {
        let parent = stmt.parent()?;
        match parent.kind() {
            "export_statement" | "ambient_declaration" => stmt = parent,
            "expression_statement" if matches!(stmt.kind(), "internal_module" | "module") => {
                stmt = parent
            }
            "program" | "statement_block" | "switch_case" | "switch_default" | "module_body" => {
                return (!stmt.has_error() && line_ends_cleanly_after(stmt, lines, false))
                    .then_some(stmt.end_position().row as u32);
            }
            _ => return None,
        }
    }
}

/// End line for a class/interface/enum/object member when it sits directly in one of `parents`
/// and its end line has no trailing code beyond an optional `,`/`;` and trivia.
fn member_insert_after_end_line(node: Node, parents: &[&str], lines: &[&str]) -> Option<u32> {
    let parent = node.parent()?;
    (parents.contains(&parent.kind()) && line_ends_cleanly_after(node, lines, true))
        .then_some(node.end_position().row as u32)
}

/// True when the callback segments in `name_path` (everything before `own_name`) are exactly
/// `ancestors`, in order. Non-callback segments (classes, methods, functions, namespaces) are
/// ignored, matching [`name_path_holds`].
fn enclosing_callbacks_match(name_path: &str, own_name: &str, ancestors: &[String]) -> bool {
    let prefix = if name_path == own_name {
        ""
    } else if let Some(head) = name_path.strip_suffix(own_name) {
        if head.ends_with('/') {
            head
        } else {
            return false;
        }
    } else {
        match name_path.rfind('/') {
            Some(at) => &name_path[..=at],
            None => "",
        }
    };
    let in_ancestors: usize = ancestors
        .iter()
        .map(|a| format!("{a}/").matches(" callback/").count())
        .sum();
    if prefix.matches(" callback/").count() != in_ancestors {
        return false;
    }
    let mut rest = prefix;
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

fn collect_js_ts_decls(
    node: Node,
    source: &str,
    lines: &[&str],
    callbacks: &mut Vec<String>,
    out: &mut Vec<JsTsDecl>,
) {
    if !node.has_error() {
        record_js_ts_decl(node, source, lines, callbacks, out);
    }

    let pushed_callback = callback_name(node, source);
    if let Some(cb) = pushed_callback {
        callbacks.push(cb);
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            collect_js_ts_decls(child, source, lines, callbacks, out);
        }
        callbacks.pop();
    } else {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            collect_js_ts_decls(child, source, lines, callbacks, out);
        }
    }
}

/// Unwrap `export_statement` / `ambient_declaration` around a statement-level declaration node.
fn unwrap_decl_wrapper(mut node: Node) -> Node {
    while matches!(node.kind(), "export_statement" | "ambient_declaration") {
        let mut c = node.walk();
        let mut inner = None;
        for child in node.named_children(&mut c) {
            if child.kind() != "comment" {
                inner = Some(child);
                break;
            }
        }
        let Some(child) = inner else { break };
        node = child;
    }
    node
}

/// Walk up from a declaration to its enclosing statement wrapper (`export_statement` /
/// `ambient_declaration`), stopping at the statement list level.
fn statement_wrapper(mut node: Node) -> Node {
    while let Some(parent) = node.parent() {
        if matches!(parent.kind(), "export_statement" | "ambient_declaration") {
            node = parent;
        } else {
            break;
        }
    }
    node
}

/// Given a `function_signature` named `name`, walk forward through contiguous same-named overload
/// siblings in the same statement list (skipping comments). Returns the trailing implementation
/// (`function_declaration` / `generator_function_declaration`) if present, otherwise the last
/// contiguous `function_signature`, so an overload set is never split between two signatures.
fn overload_set_tail<'a>(sig: Node<'a>, name: &str, source: &str) -> Node<'a> {
    let mut tail = sig;
    let mut sibling = statement_wrapper(sig).next_named_sibling();
    while let Some(next) = sibling {
        if next.kind() == "comment" {
            sibling = next.next_named_sibling();
            continue;
        }
        let inner = unwrap_decl_wrapper(next);
        let same_name = inner
            .child_by_field_name("name")
            .is_some_and(|n| &source[n.byte_range()] == name);
        if !same_name {
            break;
        }
        match inner.kind() {
            "function_signature" => {
                tail = inner;
                sibling = next.next_named_sibling();
            }
            "function_declaration" | "generator_function_declaration" => {
                return inner;
            }
            _ => break,
        }
    }
    tail
}

/// Given a `method_signature` named `name`, walk forward through contiguous same-named overload
/// siblings in the same `class_body`/`interface_body`/`object_type` (skipping comments).
fn method_overload_tail<'a>(sig: Node<'a>, name: &str, source: &str) -> Node<'a> {
    let mut tail = sig;
    let mut sibling = sig.next_named_sibling();
    while let Some(next) = sibling {
        if next.kind() == "comment" {
            sibling = next.next_named_sibling();
            continue;
        }
        let same_name = next
            .child_by_field_name("name")
            .is_some_and(|n| &source[n.byte_range()] == name);
        if !same_name {
            break;
        }
        match next.kind() {
            "method_signature" => {
                tail = next;
                sibling = next.next_named_sibling();
            }
            "method_definition" => return next,
            _ => break,
        }
    }
    tail
}

fn record_js_ts_decl(
    node: Node,
    source: &str,
    lines: &[&str],
    callbacks: &[String],
    out: &mut Vec<JsTsDecl>,
) {
    let mut push = |name_node: Node,
                    decl_start: u32,
                    own_end_line: u32,
                    insert_after_end_line: Option<u32>| {
        out.push(JsTsDecl {
            name: source[name_node.byte_range()].to_string(),
            decl_start_line: decl_start,
            name_start_line: name_node.start_position().row as u32,
            name_start_col: name_node.start_position().column as u32,
            own_end_line,
            insert_after_end_line,
            is_object_pair: false,
            enclosing_callbacks: callbacks.to_vec(),
        });
    };

    match node.kind() {
        "function_signature" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                let name = &source[name_node.byte_range()];
                let tail = overload_set_tail(node, name, source);
                if !tail.has_error() {
                    push(
                        name_node,
                        node.start_position().row as u32,
                        tail.end_position().row as u32,
                        statement_insert_after_end_line(tail, lines),
                    );
                }
            }
        }
        "function_declaration"
        | "generator_function_declaration"
        | "class_declaration"
        | "abstract_class_declaration"
        | "interface_declaration"
        | "type_alias_declaration"
        | "enum_declaration" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                push(
                    name_node,
                    node.start_position().row as u32,
                    node.end_position().row as u32,
                    statement_insert_after_end_line(node, lines),
                );
            }
        }
        "internal_module" | "module" => {
            let name_node = node.child_by_field_name("name").or_else(|| {
                let mut c = node.walk();
                for child in node.children(&mut c) {
                    if matches!(child.kind(), "identifier" | "string") {
                        return Some(child);
                    }
                }
                None
            });
            if let Some(name_node) = name_node {
                push(
                    name_node,
                    node.start_position().row as u32,
                    node.end_position().row as u32,
                    statement_insert_after_end_line(node, lines),
                );
            }
        }
        "method_definition" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                push(
                    name_node,
                    node.start_position().row as u32,
                    node.end_position().row as u32,
                    member_insert_after_end_line(node, &["class_body", "object"], lines),
                );
            }
        }
        "abstract_method_signature" | "public_field_definition" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                push(
                    name_node,
                    node.start_position().row as u32,
                    node.end_position().row as u32,
                    member_insert_after_end_line(node, &["class_body"], lines),
                );
            }
        }
        "method_signature" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                let name = &source[name_node.byte_range()];
                let tail = method_overload_tail(node, name, source);
                if !tail.has_error() {
                    push(
                        name_node,
                        node.start_position().row as u32,
                        tail.end_position().row as u32,
                        member_insert_after_end_line(
                            tail,
                            &["class_body", "interface_body", "object_type"],
                            lines,
                        ),
                    );
                }
            }
        }
        "property_signature" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                push(
                    name_node,
                    node.start_position().row as u32,
                    node.end_position().row as u32,
                    member_insert_after_end_line(node, &["interface_body", "object_type"], lines),
                );
            }
        }
        "enum_assignment" => {
            if let Some(name_node) = node.child_by_field_name("name") {
                push(
                    name_node,
                    node.start_position().row as u32,
                    node.end_position().row as u32,
                    member_insert_after_end_line(node, &["enum_body"], lines),
                );
            }
        }
        "property_identifier" if node.parent().is_some_and(|p| p.kind() == "enum_body") => {
            push(
                node,
                node.start_position().row as u32,
                node.end_position().row as u32,
                member_insert_after_end_line(node, &["enum_body"], lines),
            );
        }
        "pair" => {
            if let Some(key_node) = node.child_by_field_name("key") {
                out.push(JsTsDecl {
                    name: source[key_node.byte_range()].to_string(),
                    decl_start_line: node.start_position().row as u32,
                    name_start_line: key_node.start_position().row as u32,
                    name_start_col: key_node.start_position().column as u32,
                    own_end_line: node.end_position().row as u32,
                    insert_after_end_line: member_insert_after_end_line(node, &["object"], lines),
                    is_object_pair: true,
                    enclosing_callbacks: callbacks.to_vec(),
                });
            }
        }
        "function_expression" | "generator_function" | "class" => {
            // Named expressions (e.g. `const f = function f() {}` or `test("a", function t() {})`):
            // when assigned to a same-named `variable_declarator`, the enclosing declaration already
            // records the symbol; otherwise record only `own_end_line` (never insert-after inside
            // an expression).
            if let Some(name_node) = node.child_by_field_name("name") {
                let shadowed_by_declarator = node
                    .parent()
                    .filter(|p| p.kind() == "variable_declarator")
                    .and_then(|p| p.child_by_field_name("name"))
                    .is_some_and(|n| source[n.byte_range()] == source[name_node.byte_range()]);
                if !shadowed_by_declarator {
                    push(
                        name_node,
                        node.start_position().row as u32,
                        node.end_position().row as u32,
                        None,
                    );
                }
            }
        }
        // Non-statement-list bindings (`for (const x of xs)`, `catch (err)`, function parameters):
        // recorded with `insert_after_end_line: None` so an exact-line hit refuses instead of
        // falling back ±1 line to an unrelated same-named declaration above or below.
        "for_in_statement" => {
            if let Some(left) = node.child_by_field_name("left") {
                collect_pattern_bindings(left, None, None, source, callbacks, out);
            }
        }
        "catch_clause" => {
            if let Some(param) = node.child_by_field_name("parameter") {
                collect_pattern_bindings(param, None, None, source, callbacks, out);
            }
        }
        "required_parameter" | "optional_parameter" => {
            if let Some(pat) = node.child_by_field_name("pattern") {
                collect_pattern_bindings(pat, None, None, source, callbacks, out);
            }
        }
        "arrow_function" => {
            if let Some(param) = node.child_by_field_name("parameter") {
                collect_pattern_bindings(param, None, None, source, callbacks, out);
            }
        }
        "lexical_declaration" | "variable_declaration" => {
            let mut cursor = node.walk();
            let declarators: Vec<Node> = node
                .named_children(&mut cursor)
                .filter(|c| c.kind() == "variable_declarator")
                .collect();
            let single = declarators.len() == 1;
            let stmt_insert_end = statement_insert_after_end_line(node, lines);
            for (idx, decl) in declarators.iter().enumerate() {
                let is_last = idx + 1 == declarators.len();
                let decl_start = if single {
                    node.start_position().row as u32
                } else {
                    decl.start_position().row as u32
                };
                // Only the sole or last declarator of a statement in a statement list can safely
                // take an insert-after at the statement's end line; splicing after a non-last
                // declarator (`const a = 1, b = () => { ... };`) would split the declaration.
                let insert_after_end = if is_last { stmt_insert_end } else { None };
                if let Some(name_node) = decl.child_by_field_name("name") {
                    if name_node.kind() == "identifier" {
                        let own_end = if single {
                            node.end_position().row as u32
                        } else {
                            decl.end_position().row as u32
                        };
                        out.push(JsTsDecl {
                            name: source[name_node.byte_range()].to_string(),
                            decl_start_line: decl_start,
                            name_start_line: name_node.start_position().row as u32,
                            name_start_col: name_node.start_position().column as u32,
                            own_end_line: own_end,
                            insert_after_end_line: insert_after_end,
                            is_object_pair: false,
                            enclosing_callbacks: callbacks.to_vec(),
                        });
                    } else {
                        collect_pattern_bindings(
                            name_node,
                            None,
                            insert_after_end,
                            source,
                            callbacks,
                            out,
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

/// Extract identifier bindings from a destructuring `variable_declarator` pattern (`{ a, b }`,
/// `{ b: c }`, `{ a = 1 }`, `[x, ...rest]`). Each binding keeps its own span for `own_end_line`
/// (so `repair_symbol_range` / `replace` / `remove` never widen a binding to `} = obj;`), while
/// `insert_after_end_line` points to the enclosing statement's end line.
fn collect_pattern_bindings(
    node: Node,
    enclosing_binding_span: Option<(u32, u32)>,
    insert_after_end_line: Option<u32>,
    source: &str,
    callbacks: &[String],
    out: &mut Vec<JsTsDecl>,
) {
    match node.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => {
            let (decl_start, own_end) = enclosing_binding_span.unwrap_or((
                node.start_position().row as u32,
                node.end_position().row as u32,
            ));
            out.push(JsTsDecl {
                name: source[node.byte_range()].to_string(),
                decl_start_line: decl_start,
                name_start_line: node.start_position().row as u32,
                name_start_col: node.start_position().column as u32,
                own_end_line: own_end,
                insert_after_end_line,
                is_object_pair: false,
                enclosing_callbacks: callbacks.to_vec(),
            });
        }
        "pair_pattern" => {
            let span = enclosing_binding_span.unwrap_or((
                node.start_position().row as u32,
                node.end_position().row as u32,
            ));
            if let Some(val) = node.child_by_field_name("value") {
                collect_pattern_bindings(
                    val,
                    Some(span),
                    insert_after_end_line,
                    source,
                    callbacks,
                    out,
                );
            }
        }
        "assignment_pattern" | "object_assignment_pattern" => {
            let span = enclosing_binding_span.unwrap_or((
                node.start_position().row as u32,
                node.end_position().row as u32,
            ));
            if let Some(left) = node.child_by_field_name("left") {
                collect_pattern_bindings(
                    left,
                    Some(span),
                    insert_after_end_line,
                    source,
                    callbacks,
                    out,
                );
            }
        }
        "rest_pattern" => {
            let span = enclosing_binding_span.unwrap_or((
                node.start_position().row as u32,
                node.end_position().row as u32,
            ));
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                collect_pattern_bindings(
                    child,
                    Some(span),
                    insert_after_end_line,
                    source,
                    callbacks,
                    out,
                );
            }
        }
        "object_pattern" | "array_pattern" => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                collect_pattern_bindings(
                    child,
                    None,
                    insert_after_end_line,
                    source,
                    callbacks,
                    out,
                );
            }
        }
        _ => {}
    }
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
    callee_name_with_drop(node, source).map(|(name, _)| name)
}

/// Like [`callee_name`], also reporting whether an unnamed receiver object was dropped
/// (`a.b` → `false`; `f().b`, `/ok/.test`, `new RegExp(s).test` → `true`).
fn callee_name_with_drop(node: Node, source: &str) -> Option<(String, bool)> {
    match node.kind() {
        "identifier" => Some((source[node.byte_range()].to_string(), false)),
        "member_expression" => {
            let right = &source[node.child_by_field_name("property")?.byte_range()];
            let left = node
                .child_by_field_name("object")
                .and_then(|object| callee_name_with_drop(object, source));
            Some(match left {
                Some((left, dropped)) => (format!("{left}.{right}"), dropped),
                None => (right.to_string(), true),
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
