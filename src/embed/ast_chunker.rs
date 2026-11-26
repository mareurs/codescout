//! AST-aware code chunker with language registry.
//!
//! Provides language-specific knowledge (node types, doc comment prefixes) used
//! to split source files into semantically meaningful chunks. Uses tree-sitter
//! grammars for registered languages to extract top-level declarations, falling
//! back to the plain text chunker for unknown languages.

use std::path::Path;

use tree_sitter::{Node, Parser};

use codescout_embed::chunker::RawChunk;

/// Language-specific metadata for AST-aware chunking.
/// Language-specific metadata for AST-aware chunking.
pub struct LanguageSpec {
    /// Tree-sitter node types that represent top-level declarations.
    pub node_types: &'static [&'static str],
    /// Prefixes that introduce documentation comments.
    pub doc_prefixes: &'static [&'static str],
    /// Node types to recurse into when a container node is too large.
    ///
    /// When a node whose type is in `node_types` exceeds `chunk_size`, the
    /// chunker looks for children matching these types and emits one chunk per
    /// child instead of falling back to plain-text line splitting. This produces
    /// clean method-level chunks for `impl` blocks, classes, etc.
    ///
    /// Empty slice means no recursion (e.g. Go functions, Rust free functions).
    pub inner_node_types: &'static [&'static str],
}

/// Registry entry mapping a language name to its spec.
struct RegistryEntry {
    name: &'static str,
    spec: LanguageSpec,
}

static LANGUAGE_REGISTRY: &[RegistryEntry] = &[
    RegistryEntry {
        name: "rust",
        spec: LanguageSpec {
            node_types: &[
                "function_item",
                "struct_item",
                "enum_item",
                "trait_item",
                "impl_item",
                "mod_item",
                "type_item",
                "const_item",
                "static_item",
                "macro_definition",
            ],
            doc_prefixes: &["///", "//!"],
            // Recurse into impl/mod blocks to extract individual items.
            inner_node_types: &["function_item", "const_item", "type_item", "impl_item"],
        },
    },
    RegistryEntry {
        name: "python",
        spec: LanguageSpec {
            node_types: &[
                "function_definition",
                "class_definition",
                "decorated_definition",
                "async_function_definition",
            ],
            doc_prefixes: &["#"],
            // Recurse into class bodies to extract methods.
            inner_node_types: &[
                "function_definition",
                "decorated_definition",
                "async_function_definition",
            ],
        },
    },
    RegistryEntry {
        name: "go",
        spec: LanguageSpec {
            node_types: &[
                "function_declaration",
                "method_declaration",
                "type_declaration",
                "var_declaration",
                "const_declaration",
            ],
            doc_prefixes: &["//"],
            // Go has no class/impl containers — all declarations are top-level.
            inner_node_types: &[],
        },
    },
    RegistryEntry {
        name: "typescript",
        spec: LanguageSpec {
            node_types: &[
                "function_declaration",
                "class_declaration",
                "method_definition",
                "export_statement",
                "interface_declaration",
                "type_alias_declaration",
            ],
            doc_prefixes: &["/**", " *", "//"],
            inner_node_types: &["method_definition"],
        },
    },
    RegistryEntry {
        name: "javascript",
        spec: LanguageSpec {
            node_types: &[
                "function_declaration",
                "class_declaration",
                "method_definition",
                "export_statement",
            ],
            doc_prefixes: &["/**", " *", "//"],
            inner_node_types: &["method_definition"],
        },
    },
    RegistryEntry {
        name: "tsx",
        spec: LanguageSpec {
            node_types: &[
                "function_declaration",
                "class_declaration",
                "method_definition",
                "export_statement",
                "interface_declaration",
                "type_alias_declaration",
            ],
            doc_prefixes: &["/**", " *", "//"],
            inner_node_types: &["method_definition"],
        },
    },
    RegistryEntry {
        name: "jsx",
        spec: LanguageSpec {
            node_types: &[
                "function_declaration",
                "class_declaration",
                "method_definition",
                "export_statement",
            ],
            doc_prefixes: &["/**", " *", "//"],
            inner_node_types: &["method_definition"],
        },
    },
    RegistryEntry {
        name: "java",
        spec: LanguageSpec {
            node_types: &[
                "method_declaration",
                "class_declaration",
                "interface_declaration",
                "constructor_declaration",
                "enum_declaration",
            ],
            doc_prefixes: &["/**", " *"],
            // Recurse into class/interface bodies.
            inner_node_types: &[
                "method_declaration",
                "constructor_declaration",
                "field_declaration",
            ],
        },
    },
    RegistryEntry {
        name: "kotlin",
        spec: LanguageSpec {
            node_types: &[
                "function_declaration",
                "class_declaration",
                "object_declaration",
                "property_declaration",
            ],
            doc_prefixes: &["/**", " *"],
            inner_node_types: &["function_declaration", "property_declaration"],
        },
    },
    RegistryEntry {
        name: "bash",
        spec: LanguageSpec {
            node_types: &["function_definition"],
            doc_prefixes: &["#"],
            inner_node_types: &[],
        },
    },
];

/// A located AST node to be turned into a chunk.
#[derive(Debug, Clone)]
pub(crate) struct AstNode {
    /// 0-indexed start line.
    pub(crate) start_line: usize,
    /// 0-indexed end line (inclusive).
    pub(crate) end_line: usize,
    /// tree-sitter node kind (e.g. "function_item", "impl_item")
    pub(crate) kind: String,
    /// identifier child name extracted from the node (e.g. "foo", "MyStore")
    pub(crate) name: Option<String>,
}

/// Look up the language spec for the given language name (case-insensitive).
pub fn get_language_spec(lang: &str) -> Option<&'static LanguageSpec> {
    let lower = lang.to_lowercase();
    LANGUAGE_REGISTRY
        .iter()
        .find(|entry| entry.name == lower)
        .map(|entry| &entry.spec)
}

/// Returns `true` if the file extension indicates a markdown file.
fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            let lower = ext.to_lowercase();
            lower == "md" || lower == "markdown"
        })
        .unwrap_or(false)
}

/// Extract the identifier name from a tree-sitter node by looking for a `name` field.
fn extract_node_name(node: &tree_sitter::Node, source: &str) -> Option<String> {
    node.child_by_field_name("name")
        .and_then(|n| n.utf8_text(source.as_bytes()).ok())
        .map(|s| s.to_string())
}

/// Parses source with tree-sitter and extracts top-level AST nodes.
///
/// If `spec` is `Some`, matches against `spec.node_types`. Otherwise uses a
/// generic heuristic: named nodes spanning 3+ lines with at least one named child.
pub(crate) fn extract_ast_nodes(
    source: &str,
    ts_lang: &tree_sitter::Language,
    spec: Option<&LanguageSpec>,
) -> anyhow::Result<Vec<AstNode>> {
    let mut parser = Parser::new();
    parser.set_language(ts_lang)?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| anyhow::anyhow!("tree-sitter parse failed"))?;

    let root = tree.root_node();
    let mut nodes = Vec::new();
    let mut cursor = root.walk();

    for child in root.children(&mut cursor) {
        let is_extractable = if let Some(spec) = spec {
            spec.node_types.contains(&child.kind())
        } else {
            child.is_named()
                && (child
                    .end_position()
                    .row
                    .saturating_sub(child.start_position().row))
                    >= 2
                && has_named_child(child)
        };
        if is_extractable {
            nodes.push(AstNode {
                start_line: child.start_position().row,
                end_line: child.end_position().row,
                kind: child.kind().to_string(),
                name: extract_node_name(&child, source),
            });
        }
    }
    Ok(nodes)
}

fn has_named_child(node: Node) -> bool {
    let mut cursor = node.walk();
    let result = node.children(&mut cursor).any(|c| c.is_named());
    result
}

/// Recursively collect nodes matching `inner_types` from a tree-sitter subtree.
///
/// Recurses into non-matching nodes (e.g. `declaration_list`, `block`) but stops
/// when it finds a match — this avoids capturing nested lambdas or inner functions
/// inside methods while still finding methods at any depth inside a body node.
///
/// Stores each matched node's `start_line` as the AST node's actual start row
/// (not the doc-comment-expanded row). The caller re-expands via
/// `expand_doc_comment_start` when needed for content extent, while signature
/// extraction reads directly from `start_line` to get the real `fn …` line.
fn collect_inner_nodes(
    node: tree_sitter::Node,
    inner_types: &[&str],
    source_lines: &[&str],
    doc_prefixes: &[&str],
    line_offset: usize,
    source: &str,
    result: &mut Vec<AstNode>,
) {
    let _ = (source_lines, doc_prefixes);
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if inner_types.contains(&child.kind()) {
            let local_start = child.start_position().row;
            result.push(AstNode {
                start_line: line_offset + local_start,
                end_line: line_offset + child.end_position().row,
                kind: child.kind().to_string(),
                name: extract_node_name(&child, source),
            });
            // Do NOT recurse into matched nodes — prevents picking up nested
            // lambdas or inner functions inside method bodies.
        } else {
            collect_inner_nodes(
                child,
                inner_types,
                source_lines,
                doc_prefixes,
                line_offset,
                source,
                result,
            );
        }
    }
}

/// Extract inner declarations from a container node (impl block, class, etc.).
///
/// Re-parses the container's source text with tree-sitter and walks the resulting
/// tree to collect child nodes matching `inner_types`. Returns `None` if no inner
/// nodes are found (e.g. an empty impl block or a node with no structured children).
/// Called unconditionally for containers — each method gets its own chunk with
/// correct container context in its metadata header.
fn try_extract_inner_nodes(
    source_lines: &[&str],
    node: &AstNode,
    ts_lang: &tree_sitter::Language,
    inner_types: &[&str],
    doc_prefixes: &[&str],
) -> Option<Vec<AstNode>> {
    let node_source = source_lines[node.start_line..=node.end_line].join("\n");
    let node_lines: Vec<&str> = node_source.lines().collect();

    let mut parser = Parser::new();
    parser.set_language(ts_lang).ok()?;
    let tree = parser.parse(&node_source, None)?;

    let mut result = Vec::new();
    // `root_node()` is always a `source_file` wrapper — skip it and start at
    // the actual container node (impl_item, class_definition, etc.) so that
    // `collect_inner_nodes` iterates the container's children (methods, fields)
    // rather than collecting the container itself.
    let root = tree.root_node();
    let container = root.named_child(0).unwrap_or(root);
    collect_inner_nodes(
        container,
        inner_types,
        &node_lines,
        doc_prefixes,
        node.start_line,
        &node_source,
        &mut result,
    );

    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

/// Extract the container header (doc comment + signature line up to `{` or `:`)
/// as a `RawChunk`. Used to give the embedding model context about what `impl` or
/// class the following method chunks belong to.
fn extract_container_header(
    lines: &[&str],
    start: usize,
    end: usize,
    doc_prefixes: &[&str],
) -> RawChunk {
    let node_lines = &lines[start..end];

    // Consume any doc comment lines at the start.
    let mut sig_end = 0;
    while sig_end < node_lines.len() && is_doc_line(node_lines[sig_end], doc_prefixes) {
        sig_end += 1;
    }

    // Consume non-doc lines until the signature terminator (`{`, `:`, or `=>`).
    let sig_search_start = sig_end;
    while sig_end < node_lines.len() && (sig_end - sig_search_start) < 3 {
        sig_end += 1;
        let trimmed = node_lines[sig_end - 1].trim();
        if trimmed.contains('{') || trimmed.ends_with(':') || trimmed.contains("=>") {
            break;
        }
    }

    // Guard against an empty window (e.g. a single-line node like `impl Foo {}`).
    let sig_end = sig_end.max(1).min(node_lines.len());

    RawChunk {
        content: node_lines[..sig_end].join("\n"),
        start_line: start + 1,
        end_line: start + sig_end,
        metadata: None,
    }
}

/// Extract a compact signature from the first line of a node body.
///
/// Truncates at the first of: `{`, `:` (Python-style body delimiter),
/// `=>` (arrow function), or 100 chars. Designed for header metadata;
/// signature fidelity is not critical — only keyword matchability.
fn extract_signature(first_line: &str) -> String {
    // cap-class: NOT_A_CAP — trims a signature used only as the embedding-input header; the chunk content indexed and returned is untouched
    const MAX_LEN: usize = 100;
    let trimmed = first_line.trim_end();

    let mut end = trimmed.len();
    for delim in ["{", "=>"] {
        if let Some(i) = trimmed.find(delim) {
            end = end.min(i);
        }
    }
    // Python `def foo(): ` — truncate at trailing `:` (but not inside type annotations)
    if let Some(i) = trimmed.rfind(':') {
        // Only truncate if the colon is near the end (Python body delimiter)
        if i >= trimmed.len().saturating_sub(2) {
            end = end.min(i);
        }
    }

    let sliced = trimmed[..end].trim_end();
    if sliced.chars().count() > MAX_LEN {
        sliced.chars().take(MAX_LEN).collect::<String>()
    } else {
        sliced.to_string()
    }
}

/// Map a tree-sitter node kind to a short header keyword for a given language.
/// Used in chunk metadata headers. Returns `None` for unknown lang/node pairs.
fn kind_keyword_for_node(lang: &str, node_kind: &str) -> Option<&'static str> {
    match (lang, node_kind) {
        ("rust", "function_item") => Some("fn"),
        ("rust", "struct_item") => Some("struct"),
        ("rust", "enum_item") => Some("enum"),
        ("rust", "trait_item") => Some("trait"),
        ("rust", "impl_item") => Some("impl"),
        ("rust", "mod_item") => Some("mod"),
        ("rust", "type_item") => Some("type"),
        ("rust", "const_item") => Some("const"),
        ("rust", "static_item") => Some("static"),
        ("rust", "macro_definition") => Some("macro"),

        ("python", "function_definition") => Some("def"),
        ("python", "async_function_definition") => Some("async def"),
        ("python", "class_definition") => Some("class"),
        ("python", "decorated_definition") => Some("def"),

        ("typescript" | "tsx", "function_declaration") => Some("function"),
        ("typescript" | "tsx", "class_declaration") => Some("class"),
        ("typescript" | "tsx", "method_definition") => Some("method"),
        ("typescript" | "tsx", "interface_declaration") => Some("interface"),
        ("typescript" | "tsx", "type_alias_declaration") => Some("type"),
        ("typescript" | "tsx", "export_statement") => Some("export"),

        ("javascript" | "jsx", "function_declaration") => Some("function"),
        ("javascript" | "jsx", "class_declaration") => Some("class"),
        ("javascript" | "jsx", "method_definition") => Some("method"),
        ("javascript" | "jsx", "export_statement") => Some("export"),

        ("java", "method_declaration") => Some("method"),
        ("java", "class_declaration") => Some("class"),
        ("java", "interface_declaration") => Some("interface"),
        ("java", "constructor_declaration") => Some("constructor"),
        ("java", "enum_declaration") => Some("enum"),

        ("kotlin", "function_declaration") => Some("fun"),
        ("kotlin", "class_declaration") => Some("class"),
        ("kotlin", "object_declaration") => Some("object"),
        ("kotlin", "property_declaration") => Some("property"),

        ("go", "function_declaration") => Some("func"),
        ("go", "method_declaration") => Some("method"),
        ("go", "type_declaration") => Some("type"),
        ("go", "var_declaration") => Some("var"),
        ("go", "const_declaration") => Some("const"),

        ("bash", "function_definition") => Some("function"),

        _ => None,
    }
}

/// Build a chunk metadata header.
///
/// Format: `{file_path} :: {container_1} :: ... :: {signature_or_kind_name}`
///
/// - `signature` is used as-is when present (it already includes the kind keyword).
/// - If `signature` is None but `kind` and `name` are present, formats as `{kind} {name}`.
/// - If only `name` is present, uses name alone.
/// - If all of kind/name/signature are None: returns just `file_path` (or path + containers).
/// - If `file_path` is empty, returns None.
fn build_metadata_header(
    file_path: &str,
    container_path: &[&str],
    kind: Option<&str>,
    name: Option<&str>,
    signature: Option<&str>,
) -> Option<String> {
    if file_path.is_empty() {
        return None;
    }

    let mut parts: Vec<String> = Vec::with_capacity(container_path.len() + 2);
    parts.push(file_path.to_string());

    for c in container_path {
        parts.push((*c).to_string());
    }

    let node_part = match (kind, name, signature) {
        (_, _, Some(sig)) => Some(sig.to_string()),
        (Some(k), Some(n), None) => Some(format!("{k} {n}")),
        (None, Some(n), None) => Some(n.to_string()),
        _ => None,
    };
    if let Some(np) = node_part {
        parts.push(np);
    }

    Some(parts.join(" :: "))
}

/// Floor for a standalone chunk, in characters.
///
/// [`AST_CHUNK_TARGET`] is a *ceiling*; without a matching floor, inner-node
/// decomposition emits one embedding per declaration however small it is. A
/// one-line Kotlin enum member becomes its own vector: almost no retrievable
/// signal, a full embed round-trip, and a stored vector each. Measured on a real
/// Kotlin corpus, 5,133 of 43,582 chunks were single lines and 14,926 were ≤5
/// lines.
///
/// 250 chars sits well below the 3000-char target, so it only ever coalesces
/// declarations that were never going to carry a useful embedding on their own,
/// and leaves ordinary methods untouched.
pub const AST_CHUNK_MIN: usize = 250;

/// Coalesce runs of consecutive undersized *declaration* chunks into single chunks.
///
/// Only *adjacent and contiguous* chunks merge — the next chunk must begin on the
/// line after the previous one ends. That is what makes the reconstruction exact:
/// each chunk's content is `lines[start-1..end].join("\n")`, so joining two
/// contiguous ones with a newline reproduces `lines[first_start-1..last_end]`
/// byte for byte, with no re-slicing and no assumption about how gaps were
/// emitted upstream.
///
/// A run of one is left alone — merging needs a neighbour, and a lone small chunk
/// keeps its own symbol metadata. Merged chunks take container-level metadata
/// (`file :: Container`), since no single symbol name describes the group; the
/// declarations' own names are still in the content, so name search is unaffected.
///
/// **Gap chunks never join a run.** `nodes_to_chunks` emits a gap chunk for any
/// non-blank text between declarations and tags it with the bare file path — the
/// only chunk shape that does so, which is how they are recognised here. Two such
/// gaps bracket every decomposed container: the recursion re-derives gaps against
/// the whole file, so the first inner node yields a leading gap covering
/// everything before it, and the container's closing brace yields a trailing one.
/// Letting either into a run swallowed the declarations' own metadata — a
/// single-method `impl` collapsed into one whole-file chunk labelled
/// `file :: impl Foo`, dropping `fn build` from the embedded header entirely.
/// A gap therefore flushes the current run and passes through verbatim.
fn coalesce_small_chunks(
    chunks: Vec<RawChunk>,
    min_size: usize,
    max_size: usize,
    merged_metadata: Option<String>,
    gap_metadata: &str,
) -> Vec<RawChunk> {
    let mut out: Vec<RawChunk> = Vec::with_capacity(chunks.len());
    let mut run: Vec<RawChunk> = Vec::new();

    // Emit the accumulated run: merged when it has 2+ members, verbatim otherwise.
    fn flush(run: &mut Vec<RawChunk>, out: &mut Vec<RawChunk>, metadata: &Option<String>) {
        if run.len() < 2 {
            out.append(run);
            return;
        }
        let start_line = run[0].start_line;
        let end_line = run[run.len() - 1].end_line;
        let content = run
            .iter()
            .map(|c| c.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        run.clear();
        out.push(RawChunk {
            content,
            start_line,
            end_line,
            metadata: metadata.clone(),
        });
    }

    for chunk in chunks {
        let is_gap = chunk.metadata.as_deref() == Some(gap_metadata);
        let small = !is_gap && chunk.content.len() < min_size;
        let contiguous = run
            .last()
            .is_none_or(|prev| chunk.start_line == prev.end_line + 1);
        let running_len: usize = run.iter().map(|c| c.content.len() + 1).sum();
        let fits = running_len + chunk.content.len() <= max_size;

        if small && contiguous && fits {
            run.push(chunk);
            continue;
        }
        flush(&mut run, &mut out, &merged_metadata);
        if small {
            // Started a fresh run: it was undersized but could not join the previous
            // one (a gap in the lines, or the merge would have blown the ceiling).
            run.push(chunk);
        } else {
            out.push(chunk);
        }
    }
    flush(&mut run, &mut out, &merged_metadata);
    out
}

/// Index in `gap` where the trailing run of Rust outer attributes (`#[...]`,
/// possibly spanning lines) and doc comments begins, when that run ends the gap
/// and holds at least one attribute. Blank lines may sit inside the run.
fn trailing_attribute_run(gap: &[&str], doc_prefixes: &[&str]) -> Option<usize> {
    let mut depth: i32 = 0;
    let mut run: Option<usize> = None;
    let mut has_attr = false;
    for (i, line) in gap.iter().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let is_attr = depth > 0 || t.starts_with("#[");
        if is_attr {
            depth += t.matches('[').count() as i32 - t.matches(']').count() as i32;
            has_attr = true;
        } else if !is_doc_line(line, doc_prefixes) {
            run = None;
            has_attr = false;
            continue;
        }
        run.get_or_insert(i);
    }
    if depth == 0 && has_attr {
        run
    } else {
        None
    }
}

/// Whether the text between two declarations is worth a chunk of its own.
///
/// A gap with no letter or digit (a container's closing `}`, a stray `});`) holds
/// nothing to search for. It is embedded as its metadata header alone, and the header
/// of a gap is the file path, so its vector stands for the file name and ranks high
/// for any query that names the file. Gaps with a letter (comments, `use` lines,
/// attributes) stay.
fn gap_has_meaning(gap: &str) -> bool {
    gap.chars().any(char::is_alphanumeric)
}

/// Converts AST nodes to RawChunks, handling gaps and doc expansion.
///
/// When a node can be decomposed into inner declarations (methods, constructors,
/// etc.) via `inner_node_types`, it is always recursed into — regardless of size —
/// producing one chunk per inner declaration plus a header chunk for the container
/// signature. This gives each method its own embedding with correct container
/// context, improving retrieval precision.
///
/// Oversized nodes with no inner structure (e.g. a huge `main()`) fall back to
/// `sub_split_node` for plain-text line splitting.
///
/// Pass `ts_lang: None` to disable the recursive inner-node path (used for the
/// single-level recursion limit — inner calls never recurse further).
///
/// `window` is the 0-indexed half-open range of `source` lines this call owns.
/// The top level owns the whole file; a container recursion owns only the
/// container's body. Both gap branches derive their content from this window, so a
/// recursion cannot re-emit lines before or after its container that the outer
/// call has already chunked — see
/// `docs/issues/archive/2026-08-06-ast-chunker-recursion-duplicates-leading-gap.md`.
#[allow(clippy::too_many_arguments)]
fn nodes_to_chunks(
    source: &str,
    nodes: &[AstNode],
    chunk_size: usize,
    doc_prefixes: &[&str],
    ts_lang: Option<&tree_sitter::Language>,
    spec: Option<&LanguageSpec>,
    lang: &str,
    file_path: &str,
    container_path: &[String],
    window: (usize, usize),
) -> Vec<RawChunk> {
    let lines: Vec<&str> = source.lines().collect();
    let (win_start, win_end) = window;
    let win_end = win_end.min(lines.len());
    let mut chunks = Vec::new();
    let mut prev_end: usize = win_start;

    for node in nodes {
        let mut expanded_start = expand_doc_comment_start(&lines, node.start_line, doc_prefixes);

        // A Rust outer attribute is a sibling of the declaration in the syntax tree,
        // not part of it, so attributes ending a gap belong to the declaration that
        // follows: that declaration's chunk starts at the first of them. Only the
        // text before them stays a gap.
        if lang == "rust" && expanded_start > prev_end {
            if let Some(i) = trailing_attribute_run(&lines[prev_end..expanded_start], doc_prefixes)
            {
                expanded_start = prev_end + i;
            }
        }

        // Gap chunk: text between previous node and this one's (expanded) start.
        if expanded_start > prev_end {
            let gap_content = lines[prev_end..expanded_start].join("\n");
            if gap_has_meaning(&gap_content) {
                if gap_content.len() > chunk_size {
                    let sub = codescout_embed::chunker::split(&gap_content, chunk_size, 0);
                    for mut sc in sub {
                        // chunker::split returns 1-indexed lines relative to gap_content.
                        // prev_end is 0-indexed, so adding gives correct 1-indexed file lines.
                        sc.start_line += prev_end;
                        sc.end_line += prev_end;
                        sc.metadata = Some(file_path.to_string());
                        chunks.push(sc);
                    }
                } else {
                    chunks.push(RawChunk {
                        content: gap_content,
                        start_line: prev_end + 1,
                        end_line: expanded_start,
                        metadata: Some(file_path.to_string()),
                    });
                }
            }
        }

        // Node chunk
        let node_end = (node.end_line + 1).min(lines.len());
        let content = lines[expanded_start..node_end].join("\n");

        // Build per-node metadata helpers (used in all non-container paths).
        // Use `node.start_line` (not `expanded_start`) so the signature comes from
        // the actual AST node — otherwise doc comments get picked up as the signature.
        let kind_kw = kind_keyword_for_node(lang, &node.kind);
        let first_line = lines.get(node.start_line).copied().unwrap_or("");
        let sig_str = extract_signature(first_line);
        let sig_opt: Option<&str> = if sig_str.is_empty() {
            None
        } else {
            Some(&sig_str)
        };
        let container_refs: Vec<&str> = container_path.iter().map(|s| s.as_str()).collect();

        // Try inner-node decomposition FIRST (regardless of size) — any container
        // with extractable inner nodes is always split so methods get their own chunks.
        let inner_nodes = spec
            .filter(|s| !s.inner_node_types.is_empty())
            .zip(ts_lang)
            .and_then(|(s, ts)| {
                try_extract_inner_nodes(&lines, node, ts, s.inner_node_types, doc_prefixes)
            });

        if let Some(inner) = inner_nodes {
            // Build a container descriptor for child metadata context.
            // Prefer the signature (e.g. "impl MyStore") over a plain kind+name fallback.
            let container_desc = if !sig_str.is_empty() {
                sig_str.clone()
            } else if let (Some(k), Some(n)) = (kind_kw, node.name.as_deref()) {
                format!("{k} {n}")
            } else if let Some(n) = node.name.as_deref() {
                n.to_string()
            } else {
                node.kind.clone()
            };

            // Emit a header chunk (impl/class signature) for embedding context.
            let mut header =
                extract_container_header(&lines, expanded_start, node_end, doc_prefixes);
            // `end_line` is 1-indexed inclusive, so it doubles as the 0-indexed
            // exclusive end of the header — i.e. where the container's body starts.
            let body_start = header.end_line;
            if !header.content.trim().is_empty() {
                header.metadata = build_metadata_header(
                    file_path,
                    &container_refs,
                    None,
                    Some(&container_desc),
                    None,
                );
                chunks.push(header);
            }

            // Recursively chunk inner nodes with this container in the path.
            // Pass None/None for ts_lang/spec to prevent further recursion —
            // oversized inner methods fall through to sub_split_node.
            let mut inner_container = container_path.to_vec();
            inner_container.push(container_desc);
            let inner_chunks = nodes_to_chunks(
                source,
                &inner,
                chunk_size,
                doc_prefixes,
                None,
                None,
                lang,
                file_path,
                &inner_container,
                // The container's body only. Anything outside it belongs to this
                // call's own gap branches, not the recursion's.
                (body_start, node_end),
            );
            // Apply the floor here rather than inside the recursion: this is the
            // only path that decomposes regardless of size, so it is the only one
            // that can produce a run of one-line chunks. Container-level metadata
            // for anything merged — no single symbol name describes the group.
            let inner_refs: Vec<&str> = inner_container.iter().map(|s| s.as_str()).collect();
            let merged_metadata = build_metadata_header(file_path, &inner_refs, None, None, None);
            chunks.extend(coalesce_small_chunks(
                inner_chunks,
                AST_CHUNK_MIN,
                chunk_size,
                merged_metadata,
                file_path,
            ));
        } else if content.len() <= chunk_size {
            // Single symbol chunk — fits in one chunk, no inner structure.
            let metadata = build_metadata_header(
                file_path,
                &container_refs,
                kind_kw,
                node.name.as_deref(),
                sig_opt,
            );
            chunks.push(RawChunk {
                content,
                start_line: expanded_start + 1,
                end_line: node_end,
                metadata,
            });
        } else {
            // Oversized node with no inner structure — fall back to prefix +
            // plain-text sub-splitting. All pieces share the parent symbol's metadata.
            let sub_metadata = build_metadata_header(
                file_path,
                &container_refs,
                kind_kw,
                node.name.as_deref(),
                sig_opt,
            );
            let mut sub =
                sub_split_node(&lines, expanded_start, node_end, chunk_size, doc_prefixes);
            for c in &mut sub {
                c.metadata = sub_metadata.clone();
            }
            chunks.extend(sub);
        }

        prev_end = node_end;
    }

    // Trailing gap — bounded by the window, so a container recursion emits its
    // own closing brace and nothing beyond it.
    if prev_end < win_end {
        let gap_content = lines[prev_end..win_end].join("\n");
        if gap_has_meaning(&gap_content) {
            if gap_content.len() > chunk_size {
                let sub = codescout_embed::chunker::split(&gap_content, chunk_size, 0);
                for mut sc in sub {
                    sc.start_line += prev_end;
                    sc.end_line += prev_end;
                    sc.metadata = Some(file_path.to_string());
                    chunks.push(sc);
                }
            } else {
                chunks.push(RawChunk {
                    content: gap_content,
                    start_line: prev_end + 1,
                    end_line: win_end,
                    metadata: Some(file_path.to_string()),
                });
            }
        }
    }

    chunks
}

/// Sub-split an oversized AST node, prepending doc comment + signature prefix
/// to every sub-chunk so each chunk retains the context of what it belongs to.
/// Sub-split an oversized AST node, prepending doc comment + signature prefix
/// to every sub-chunk so each chunk retains the context of what it belongs to.
///
/// Used as a last-resort fallback for nodes with no inner structure (e.g. a
/// 400-line `main()` function). Overlap is 0 — each sub-chunk is distinct.
fn sub_split_node(
    lines: &[&str],
    start: usize,
    end: usize,
    chunk_size: usize,
    doc_prefixes: &[&str],
) -> Vec<RawChunk> {
    let node_lines = &lines[start..end];

    // --- Step 1: Extract the prefix (doc comment + signature) ---
    let mut sig_end = 0; // exclusive index into node_lines where prefix ends

    // Consume doc comment lines from the start.
    while sig_end < node_lines.len() && is_doc_line(node_lines[sig_end], doc_prefixes) {
        sig_end += 1;
    }

    // After doc lines, consume non-doc lines until we find a signature terminator
    // (line containing `{`, ending with `:`, or containing `=>`). Cap at 3 non-doc lines.
    let sig_search_start = sig_end;
    let max_sig_lines = 3;
    while sig_end < node_lines.len() && (sig_end - sig_search_start) < max_sig_lines {
        sig_end += 1;
        let line = node_lines[sig_end - 1];
        let trimmed = line.trim();
        if trimmed.contains('{') || trimmed.ends_with(':') || trimmed.contains("=>") {
            break;
        }
    }

    let prefix = node_lines[..sig_end].join("\n");

    // --- Step 2: Sub-split the body ---
    let body_lines = &node_lines[sig_end..];
    if body_lines.is_empty() {
        // No body beyond the prefix — emit as single chunk
        return vec![RawChunk {
            content: node_lines.join("\n"),
            start_line: start + 1,
            end_line: end,
            metadata: None,
        }];
    }

    let continued_marker = "    // ... (continued)";
    let overhead = prefix.len() + 1 /* newline */ + continued_marker.len() + 1 /* newline */;
    let body_chunk_size = if chunk_size > overhead {
        chunk_size - overhead
    } else {
        // Pathological: chunk_size is tiny, just use a minimal body budget
        chunk_size / 2
    };

    let body_text = body_lines.join("\n");
    // Overlap is 0 — AST chunks have clean boundaries; no fragments should repeat.
    let sub_chunks = codescout_embed::chunker::split(&body_text, body_chunk_size, 0);

    // --- Step 3: Prepend prefix to each sub-chunk ---
    sub_chunks
        .into_iter()
        .enumerate()
        .map(|(i, sc)| {
            let content = if i == 0 {
                format!("{}\n{}", prefix, sc.content)
            } else {
                format!("{}\n{}\n{}", prefix, continued_marker, sc.content)
            };

            // sc.start_line / sc.end_line are 1-indexed relative to body_text.
            // Convert to file-level 1-indexed line numbers.
            let body_offset = start + sig_end; // 0-indexed file line where body starts
            let start_line = if i == 0 {
                start + 1 // include prefix lines
            } else {
                body_offset + sc.start_line // sc.start_line is 1-indexed
            };
            let end_line = body_offset + sc.end_line; // sc.end_line is 1-indexed inclusive

            RawChunk {
                content,
                start_line,
                end_line,
                metadata: None,
            }
        })
        .collect()
}

/// Target chunk size for AST-aware splitting (~60-80 lines of code).
///
/// This caps the AST chunker independently of the model's context window.
/// The model limit (`chunk_size_for_model`) governs what the embedding API can
/// accept; this constant governs what produces *good* embeddings for retrieval.
/// Smaller chunks → sharper semantic signal → more precise search results.
///
/// 3000 chars ≈ 1000 tokens — fits comfortably in any embedding model context,
/// covers most single functions without splitting, and forces impl/class blocks
/// to decompose into per-method chunks via recursive inner-node extraction.
pub const AST_CHUNK_TARGET: usize = 3000;

/// Split a source file into chunks, using language-aware strategies where possible.
///
/// - Returns empty for empty source.
/// - Delegates to `split_markdown` for markdown files.
/// - Uses AST-based splitting for registered languages, with recursive inner-node
///   extraction for container nodes (impl blocks, classes, etc.) regardless of size.
/// - Falls through to the plain text `split` for unrecognised languages.
/// - **Post-pass:** any chunk still larger than `target` (e.g. an indivisible
///   AST node like a single large function body) is line-split via the plain-text
///   chunker so no chunk ever exceeds the configured size. This protects remote
///   embedders whose physical batch size caps the per-input token count.
///
/// `chunk_overlap` has been removed: AST chunks have clean semantic boundaries,
/// so overlap is meaningless. The plain-text fallback paths also use 0 overlap.
pub fn split_file(source: &str, lang: &str, path: &Path, chunk_size: usize) -> Vec<RawChunk> {
    if source.is_empty() {
        return vec![];
    }

    // Cap all paths at AST_CHUNK_TARGET — smaller chunks produce sharper
    // embeddings for retrieval regardless of file type.
    let target = chunk_size.min(AST_CHUNK_TARGET);

    let file_path_str = path.to_string_lossy();
    let container_path: Vec<String> = Vec::new();

    let chunks = if is_markdown(path) {
        codescout_embed::chunker::split_markdown(source, target, 0)
    } else if let Some(ts_lang) = crate::ast::get_ts_language(lang) {
        let spec = get_language_spec(lang);
        if let Ok(nodes) = extract_ast_nodes(source, &ts_lang, spec) {
            if !nodes.is_empty() {
                let doc_prefixes = spec.map(|s| s.doc_prefixes).unwrap_or(&["//"] as &[&str]);
                nodes_to_chunks(
                    source,
                    &nodes,
                    target,
                    doc_prefixes,
                    Some(&ts_lang),
                    spec,
                    lang,
                    &file_path_str,
                    &container_path,
                    // The top level owns every line in the file.
                    (0, source.lines().count()),
                )
            } else {
                codescout_embed::chunker::split(source, target, 0)
            }
        } else {
            codescout_embed::chunker::split(source, target, 0)
        }
    } else {
        // Fallback to line-based splitting
        codescout_embed::chunker::split(source, target, 0)
    };

    enforce_max_chunk_size(chunks, target)
}

/// Post-process pass: split any chunk whose content exceeds `target` chars.
///
/// AST chunkers can emit a single chunk per indivisible node (e.g. a big
/// function body with no inner splittable structure). Without this guard,
/// such chunks reach the embedder at their natural size, which on remote
/// embedders with a small `--ubatch-size` produces HTTP 500 errors.
///
/// Splitting strategy (in order):
///   1. Line-based via `chunker::split` — preserves AST/line semantics.
///   2. Char-based slice on UTF-8 boundaries — last-resort for content
///      that's a single long line (minified JS, base64 blobs, generated
///      code without newlines). Without this fallback, line-based splitting
///      cannot reduce a 10K-char single-line chunk and the embedder still
///      OOMs.
///
/// Sub-chunk line numbers are computed relative to the parent chunk's
/// `start_line` so absolute file positions are preserved.
fn enforce_max_chunk_size(chunks: Vec<RawChunk>, target: usize) -> Vec<RawChunk> {
    let mut out = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        if chunk.content.len() <= target {
            out.push(chunk);
            continue;
        }
        let parent_offset = chunk.start_line.saturating_sub(1);
        for sub in codescout_embed::chunker::split(&chunk.content, target, 0) {
            if sub.content.len() <= target {
                out.push(RawChunk {
                    content: sub.content,
                    start_line: sub.start_line + parent_offset,
                    end_line: sub.end_line + parent_offset,
                    metadata: None,
                });
                continue;
            }
            // Line-based split couldn't reduce — single line longer than
            // target. Slice on UTF-8 char boundaries as last resort. All
            // slices land on the same line range as the original sub-chunk.
            let abs_start = sub.start_line + parent_offset;
            let abs_end = sub.end_line + parent_offset;
            for piece in slice_on_char_boundary(&sub.content, target) {
                out.push(RawChunk {
                    content: piece,
                    start_line: abs_start,
                    end_line: abs_end,
                    metadata: None,
                });
            }
        }
    }
    out
}

/// Slice `s` into pieces no larger than `max_bytes`, cutting only on UTF-8
/// character boundaries (never mid-codepoint).
fn slice_on_char_boundary(s: &str, max_bytes: usize) -> Vec<String> {
    if max_bytes == 0 || s.is_empty() {
        return vec![s.to_string()];
    }
    let mut pieces = Vec::new();
    let bytes = s.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        let mut end = (start + max_bytes).min(bytes.len());
        // Walk back to the nearest char boundary.
        while end > start && !s.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            // Single codepoint larger than max_bytes — emit it whole rather
            // than infinite-loop. Pathological input only.
            end = (start + max_bytes).min(bytes.len());
            while end < bytes.len() && !s.is_char_boundary(end) {
                end += 1;
            }
        }
        pieces.push(s[start..end].to_string());
        start = end;
    }
    pieces
}

/// Returns `true` if the given line is a doc comment line.
///
/// A line is considered a doc comment if:
/// - Its trimmed form starts with any of the given `doc_prefixes`, or
/// - Its trimmed form is `*/` (closing a block doc comment).
pub fn is_doc_line(line: &str, doc_prefixes: &[&str]) -> bool {
    let trimmed = line.trim_start();
    if trimmed.is_empty() {
        return false;
    }
    // Closing `*/` always matches as part of a block doc comment.
    if trimmed.starts_with("*/") {
        return true;
    }
    doc_prefixes.iter().any(|prefix| {
        // Check the trimmed line for prefixes without leading whitespace,
        // and the original line for prefixes that include leading whitespace
        // (e.g. " *" in Javadoc blocks).
        trimmed.starts_with(prefix) || line.starts_with(prefix)
    })
}

/// Expand a node's start line upward to include preceding doc comments.
///
/// Scans backward from `node_start_line`, skipping blank lines, to find
/// contiguous doc comment lines. Returns the earliest line that is part of
/// the doc comment block, or `node_start_line` if none is found.
pub fn expand_doc_comment_start(
    lines: &[&str],
    node_start_line: usize,
    doc_prefixes: &[&str],
) -> usize {
    if node_start_line == 0 {
        return 0;
    }

    // Phase 1: skip blank lines immediately above the node (max 2).
    let mut cursor = node_start_line;
    let mut blank_count = 0;
    while cursor > 0 && lines[cursor - 1].trim().is_empty() && blank_count < 2 {
        cursor -= 1;
        blank_count += 1;
    }

    // If we only found blank lines all the way to the top, no doc comment.
    if cursor == 0 && lines[0].trim().is_empty() {
        return node_start_line;
    }

    // Check if the line at cursor-1 is a doc line.
    if cursor == 0 || !is_doc_line(lines[cursor - 1], doc_prefixes) {
        return node_start_line;
    }

    // Phase 2: consume contiguous doc comment lines upward.
    let mut doc_start = cursor - 1;
    while doc_start > 0 && is_doc_line(lines[doc_start - 1], doc_prefixes) {
        doc_start -= 1;
    }

    doc_start
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- Registry lookup ----------

    #[test]
    fn registry_lookup_all_languages() {
        let languages = [
            "rust",
            "python",
            "go",
            "typescript",
            "javascript",
            "tsx",
            "jsx",
            "java",
            "kotlin",
            "bash",
        ];
        for lang in &languages {
            let spec = get_language_spec(lang);
            assert!(
                spec.is_some(),
                "expected LanguageSpec for '{}', got None",
                lang
            );
            let spec = spec.unwrap();
            assert!(
                !spec.node_types.is_empty(),
                "'{}' should have node_types",
                lang
            );
            assert!(
                !spec.doc_prefixes.is_empty(),
                "'{}' should have doc_prefixes",
                lang
            );
        }
    }

    #[test]
    fn registry_lookup_case_insensitive() {
        assert!(get_language_spec("Rust").is_some());
        assert!(get_language_spec("PYTHON").is_some());
        assert!(get_language_spec("TypeScript").is_some());
    }

    #[test]
    fn registry_returns_none_for_unknown() {
        assert!(get_language_spec("haskell").is_none());
        assert!(get_language_spec("brainfuck").is_none());
        assert!(get_language_spec("").is_none());
    }

    // ---------- split_file ----------

    #[test]
    fn split_file_empty_source() {
        let chunks = split_file("", "rust", Path::new("main.rs"), 4000);
        assert!(chunks.is_empty());
    }

    #[test]
    fn split_file_markdown_delegates_to_markdown_splitter() {
        let source = "# Heading\n\nIntro.\n\n## Section\n\nBody text.\n";
        let chunks = split_file(source, "markdown", Path::new("README.md"), 4000);
        assert!(!chunks.is_empty());
        // Markdown splitter splits on headings, so we should get at least 2 chunks
        assert!(
            chunks.len() >= 2,
            "expected markdown heading split, got {} chunks",
            chunks.len()
        );
        assert!(chunks[0].content.contains("Heading"));
        assert!(chunks.iter().any(|c| c.content.contains("Section")));
    }

    #[test]
    fn split_file_markdown_uppercase_extension() {
        let source = "# Title\n\nText.\n\n## Part Two\n\nMore text.\n";
        let chunks = split_file(source, "markdown", Path::new("NOTES.MD"), 4000);
        assert!(chunks.len() >= 2, "should recognise .MD as markdown");
    }

    #[test]
    fn split_file_unknown_lang_falls_through_to_plain_split() {
        let source = "line 1\nline 2\nline 3\n";
        let chunks = split_file(source, "unknown_lang", Path::new("file.xyz"), 4000);
        assert!(!chunks.is_empty());
        assert_eq!(chunks[0].start_line, 1);
    }
    /// Indivisible AST node larger than `chunk_size` must be split by the
    /// post-pass — protects remote embedders with small physical batch limits.
    #[test]
    fn split_file_enforces_max_chunk_size_on_oversized_node() {
        // Large Rust function with no inner splittable structure — would
        // produce one giant chunk without the post-pass cap.
        let mut body = String::from("pub fn huge() -> i32 {\n");
        for i in 0..200 {
            body.push_str(&format!("    let v{i} = {i};\n"));
        }
        body.push_str("    0\n}\n");
        let chunks = split_file(&body, "rust", Path::new("lib.rs"), 800);
        assert!(!chunks.is_empty());
        for c in &chunks {
            assert!(
                c.content.len() <= 800,
                "chunk len {} exceeds target 800; chunks={}",
                c.content.len(),
                chunks.len()
            );
        }
        // Should produce multiple chunks (~200 lines / 800 chars).
        assert!(
            chunks.len() >= 2,
            "expected post-pass split, got {} chunks",
            chunks.len()
        );
    }

    /// Post-pass preserves absolute file line numbers when sub-splitting.
    #[test]
    fn split_file_post_pass_preserves_absolute_line_numbers() {
        let mut src = String::new();
        // Pad with 50 leading non-AST lines so the function starts at line 51.
        for i in 0..50 {
            src.push_str(&format!("// preamble {i}\n"));
        }
        src.push_str("pub fn big() {\n");
        for i in 0..200 {
            src.push_str(&format!("    let v{i} = {i};\n"));
        }
        src.push_str("}\n");
        let chunks = split_file(&src, "rust", Path::new("lib.rs"), 800);
        assert!(chunks.len() >= 2);
        // Every chunk's lines must lie within the file (1..=total_lines).
        let total_lines = src.lines().count();
        for c in &chunks {
            assert!(
                c.start_line >= 1 && c.end_line <= total_lines,
                "chunk lines {}-{} out of file range 1-{}",
                c.start_line,
                c.end_line,
                total_lines
            );
            assert!(
                c.start_line <= c.end_line,
                "chunk start {} > end {}",
                c.start_line,
                c.end_line
            );
        }
    }

    /// Plain-text fallback path (unknown language) also honors the cap.
    #[test]
    fn split_file_post_pass_applies_to_plain_text_path() {
        // Single long line that the line-based splitter alone would emit as
        // one chunk regardless of size.
        let src = "x".repeat(5000) + "\n";
        let chunks = split_file(&src, "unknown_xyz", Path::new("a.xyz"), 1000);
        for c in &chunks {
            assert!(
                c.content.len() <= 1000,
                "plain-text chunk len {} exceeds target",
                c.content.len()
            );
        }
    }

    /// `enforce_max_chunk_size` is idempotent — chunks already under the cap
    /// pass through unchanged.
    #[test]
    fn enforce_max_chunk_size_is_noop_for_small_chunks() {
        let small = vec![
            RawChunk {
                content: "fn a() {}".into(),
                start_line: 1,
                end_line: 1,
                metadata: None,
            },
            RawChunk {
                content: "fn b() {}".into(),
                start_line: 3,
                end_line: 3,
                metadata: None,
            },
        ];
        let out = enforce_max_chunk_size(small.clone(), 1000);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].content, small[0].content);
        assert_eq!(out[0].start_line, 1);
        assert_eq!(out[1].start_line, 3);
    }
    /// `slice_on_char_boundary` never splits a UTF-8 codepoint mid-byte.
    #[test]
    fn slice_on_char_boundary_respects_utf8() {
        // Each emoji is 4 bytes; max 5 bytes per slice forces a boundary split.
        let s = "🦀🦀🦀🦀";
        let pieces = slice_on_char_boundary(s, 5);
        // All pieces must be valid UTF-8 (already guaranteed by &str return type)
        // and every char count must be > 0.
        assert!(!pieces.is_empty());
        let total: String = pieces.join("");
        assert_eq!(total, s, "round-trip must equal original");
        for p in &pieces {
            assert!(!p.is_empty());
            // Each piece must be ≤ max_bytes OR contain a single oversized codepoint.
            assert!(
                p.len() <= 5 || p.chars().count() == 1,
                "piece {p:?} ({} bytes) violates cap",
                p.len()
            );
        }
    }

    /// Ascii-only round-trip — basic correctness check.
    #[test]
    fn slice_on_char_boundary_ascii_round_trip() {
        let s = "hello world this is a long string";
        let pieces = slice_on_char_boundary(s, 7);
        assert_eq!(pieces.join(""), s);
        for p in &pieces {
            assert!(p.len() <= 7);
        }
    }

    #[test]
    fn split_file_known_lang_uses_ast_split() {
        // Known languages now use AST-based splitting; a small function is still 1 chunk
        let source = "fn main() {\n    println!(\"hello\");\n}\n";
        let chunks = split_file(source, "rust", Path::new("main.rs"), 4000);
        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].content.contains("fn main"));
    }

    // ---------- Doc comment expansion ----------

    #[test]
    fn expand_doc_comments_rust() {
        let source =
            "use std::io;\n\n/// Adds two numbers.\n/// Returns the sum.\nfn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n";
        let lines: Vec<&str> = source.lines().collect();
        // fn add is at line index 4 (0-indexed)
        let expanded = expand_doc_comment_start(&lines, 4, &["///", "//!"]);
        assert_eq!(expanded, 2, "should expand to include both /// lines");
    }

    #[test]
    fn expand_doc_comments_java_block() {
        let source = "import foo;\n\n/**\n * Does something.\n */\npublic void doIt() {\n}\n";
        let lines: Vec<&str> = source.lines().collect();
        // method starts at line index 5 (0-indexed)
        let expanded = expand_doc_comment_start(&lines, 5, &["/**", " *", " */"]);
        assert_eq!(expanded, 2, "should expand to include /** block");
    }

    #[test]
    fn expand_doc_comments_none() {
        let source = "use std::io;\n\nfn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n";
        let lines: Vec<&str> = source.lines().collect();
        let expanded = expand_doc_comment_start(&lines, 2, &["///", "//!"]);
        assert_eq!(expanded, 2, "no doc comment — should not expand");
    }

    #[test]
    fn expand_skips_blank_lines_between_doc_and_node() {
        let source = "/// Documented.\n\nfn foo() {}\n";
        let lines: Vec<&str> = source.lines().collect();
        let expanded = expand_doc_comment_start(&lines, 2, &["///"]);
        assert_eq!(expanded, 0, "should cross blank line to find doc comment");
    }

    #[test]
    fn expand_at_line_zero() {
        let source = "fn foo() {}\n";
        let lines: Vec<&str> = source.lines().collect();
        let expanded = expand_doc_comment_start(&lines, 0, &["///"]);
        assert_eq!(expanded, 0, "already at start — no expansion possible");
    }

    #[test]
    fn is_doc_line_matches_prefix() {
        assert!(is_doc_line("/// hello", &["///"]));
        assert!(is_doc_line("  /// indented", &["///"]));
        assert!(is_doc_line(" * middle of block", &[" *"]));
        assert!(is_doc_line(" */", &[" *"]));
        assert!(is_doc_line("*/", &[]), "closing */ always matches");
    }

    #[test]
    fn is_doc_line_rejects_non_doc() {
        assert!(!is_doc_line("fn foo() {}", &["///"]));
        assert!(!is_doc_line("// regular comment", &["///"]));
        assert!(!is_doc_line("", &["///"]));
    }

    // ---------- AST-based splitting ----------

    #[test]
    fn ast_split_rust_two_functions() {
        let source = "use std::io;\n\n/// Adds two numbers.\nfn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n\n/// Subtracts b from a.\nfn sub(a: i32, b: i32) -> i32 {\n    a - b\n}\n";
        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);
        assert!(chunks.len() >= 2, "got {} chunks", chunks.len());
        let add_chunk = chunks
            .iter()
            .find(|c| c.content.contains("fn add"))
            .expect("add chunk");
        assert!(
            add_chunk.content.contains("/// Adds two numbers"),
            "add chunk should include doc"
        );
        let sub_chunk = chunks
            .iter()
            .find(|c| c.content.contains("fn sub"))
            .expect("sub chunk");
        assert!(
            sub_chunk.content.contains("/// Subtracts"),
            "sub chunk should include doc"
        );
        assert!(
            !add_chunk.content.contains("fn sub"),
            "add chunk should not contain sub"
        );
    }

    #[test]
    fn ast_split_python_function_with_comment() {
        let source = "import os\n\n# Helper to greet.\ndef greet(name):\n    return f'Hello {name}'\n\nclass Greeter:\n    def __init__(self, name):\n        self.name = name\n";
        let chunks = split_file(source, "python", Path::new("test.py"), 4000);
        assert!(
            chunks.len() >= 2,
            "should split into function + class, got {}",
            chunks.len()
        );
        let greet_chunk = chunks
            .iter()
            .find(|c| c.content.contains("def greet"))
            .expect("greet chunk");
        assert!(
            greet_chunk.content.contains("# Helper"),
            "greet should include doc comment"
        );
    }

    #[test]
    fn ast_split_preserves_line_numbers() {
        let source = "/// First.\nfn first() {}\n\n/// Second.\nfn second() {}\n";
        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);
        let first = chunks
            .iter()
            .find(|c| c.content.contains("fn first"))
            .unwrap();
        assert_eq!(
            first.start_line, 1,
            "first fn starts at line 1 (includes doc)"
        );
        let second = chunks
            .iter()
            .find(|c| c.content.contains("fn second"))
            .unwrap();
        assert_eq!(
            second.start_line, 4,
            "second fn starts at line 4 (includes doc)"
        );
    }

    #[test]
    fn ast_split_captures_gap_text() {
        let source = "use std::io;\nuse std::fmt;\n\nfn foo() {}\n";
        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);
        // Should have a gap chunk for the use statements and a chunk for foo
        let has_use = chunks.iter().any(|c| c.content.contains("use std::io"));
        let has_fn = chunks.iter().any(|c| c.content.contains("fn foo"));
        assert!(has_use, "should capture use statements as gap chunk");
        assert!(has_fn, "should capture function");
    }

    // ---------- Sub-split with prefix ----------

    #[test]
    fn oversized_node_is_sub_split_with_prefix() {
        let mut source = String::from("/// Important function.\nfn big() {\n");
        for i in 0..50 {
            source.push_str(&format!("    let x{} = {};\n", i, i));
        }
        source.push_str("}\n");

        let chunks = split_file(&source, "rust", Path::new("test.rs"), 300);
        assert!(
            chunks.len() > 1,
            "oversized fn should be sub-split, got {}",
            chunks.len()
        );

        // Every sub-chunk should contain the doc + signature prefix
        for (i, chunk) in chunks.iter().enumerate() {
            assert!(
                chunk.content.contains("/// Important function"),
                "sub-chunk {} missing doc prefix",
                i
            );
            assert!(
                chunk.content.contains("fn big()"),
                "sub-chunk {} missing signature prefix",
                i
            );
        }

        // First chunk should NOT have the "(continued)" marker
        assert!(!chunks[0].content.contains("(continued)"));
        // Second+ chunks should have it
        if chunks.len() > 1 {
            assert!(chunks[1].content.contains("(continued)"));
        }
    }

    #[test]
    fn sub_split_covers_all_body_lines() {
        let mut source = String::from("fn big() {\n");
        let body_lines: Vec<String> = (0..40)
            .map(|i| format!("    let x{} = {};", i, i))
            .collect();
        source.push_str(&body_lines.join("\n"));
        source.push_str("\n}\n");

        let chunks = split_file(&source, "rust", Path::new("test.rs"), 200);
        // Every body line should appear in at least one chunk
        for (i, body_line) in body_lines.iter().enumerate() {
            let covered = chunks
                .iter()
                .any(|c| c.content.contains(body_line.as_str()));
            assert!(covered, "body line {} not covered: {}", i, body_line);
        }
    }

    // ---------- Generic heuristic (no registry entry) ----------

    #[test]
    fn generic_heuristic_extracts_multiline_named_nodes() {
        // Use Rust grammar but call extract_ast_nodes with spec=None
        let source =
            "fn hello() {\n    println!(\"hi\");\n}\n\nfn world() {\n    println!(\"world\");\n}\n";
        let ts_lang: tree_sitter::Language = tree_sitter_rust::LANGUAGE.into();
        let nodes = extract_ast_nodes(source, &ts_lang, None).unwrap();
        assert_eq!(nodes.len(), 2, "generic heuristic should find 2 functions");
    }

    #[test]
    fn generic_heuristic_ignores_single_line_nodes() {
        let source =
            "use std::io;\nuse std::fmt;\n\nfn multi_line() {\n    let x = 1;\n    let y = 2;\n}\n";
        let ts_lang: tree_sitter::Language = tree_sitter_rust::LANGUAGE.into();
        let nodes = extract_ast_nodes(source, &ts_lang, None).unwrap();
        // use statements are single-line — should be ignored by heuristic
        assert_eq!(nodes.len(), 1, "should only find multi_line fn");
    }

    // ---------- Error resilience & fallback ----------

    #[test]
    fn broken_syntax_falls_back_to_line_splitting() {
        let source = "fn broken( { {{ missing close\n    let x = 1;\n    let y = 2;\n";
        // Should not panic — falls back to line-based
        let chunks = split_file(source, "rust", Path::new("test.rs"), 200);
        assert!(
            !chunks.is_empty(),
            "broken syntax should still produce chunks via fallback"
        );
    }

    #[test]
    fn ast_with_no_extractable_nodes_falls_back() {
        // A file with only comments and blank lines
        let source = "// just a comment\n// another comment\n\n";
        let chunks = split_file(source, "rust", Path::new("test.rs"), 200);
        assert!(
            !chunks.is_empty(),
            "should fall back to line-based for comment-only files"
        );
    }

    // ---------- Additional language coverage ----------

    #[test]
    fn ast_split_go_function_with_doc() {
        let source = "package main\n\nimport \"fmt\"\n\n// Greet prints a greeting.\nfunc Greet(name string) {\n\tfmt.Println(\"Hello\", name)\n}\n\n// Add returns the sum.\nfunc Add(a, b int) int {\n\treturn a + b\n}\n";
        let chunks = split_file(source, "go", Path::new("main.go"), 4000);
        assert!(
            chunks.len() >= 2,
            "Go should split into 2+ chunks, got {}",
            chunks.len()
        );
        let greet = chunks
            .iter()
            .find(|c| c.content.contains("func Greet"))
            .expect("Greet chunk");
        assert!(
            greet.content.contains("// Greet prints"),
            "Go func should include doc comment"
        );
        let add = chunks
            .iter()
            .find(|c| c.content.contains("func Add"))
            .expect("Add chunk");
        assert!(
            !greet.content.contains("func Add"),
            "Greet chunk should not contain Add"
        );
        assert!(
            add.content.contains("// Add returns"),
            "Add should include doc comment"
        );
    }

    #[test]
    fn ast_split_typescript_with_jsdoc() {
        let source = "import { foo } from 'bar';\n\n/**\n * Adds two numbers.\n * @param a first\n * @param b second\n */\nfunction add(a: number, b: number): number {\n    return a + b;\n}\n\nfunction sub(a: number, b: number): number {\n    return a - b;\n}\n";
        let chunks = split_file(source, "typescript", Path::new("math.ts"), 4000);
        assert!(chunks.len() >= 2, "TS should split, got {}", chunks.len());
        let add_chunk = chunks
            .iter()
            .find(|c| c.content.contains("function add"))
            .expect("add chunk");
        assert!(
            add_chunk.content.contains("Adds two numbers"),
            "TS func should include JSDoc"
        );
    }

    #[test]
    fn ast_split_trailing_gap_captured() {
        let source = "fn foo() {\n    1\n}\n\n// trailing comment\nconst X: i32 = 42;\n";
        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);
        let has_trailing = chunks
            .iter()
            .any(|c| c.content.contains("trailing comment"));
        assert!(has_trailing, "trailing gap text should be captured");
    }

    /// A chunk whose whole content is outer attribute lines and nothing else.
    fn is_attribute_only(c: &RawChunk) -> bool {
        let t = c.content.trim();
        t.starts_with("#[")
            && t.lines()
                .all(|l| l.trim().is_empty() || l.trim().starts_with("#["))
    }

    #[test]
    fn rust_attribute_stays_with_the_declaration_it_decorates() {
        // Top level and inside a container (`mod tests`), where the bug was measured.
        let source = "#[test]\nfn first_test() {}\n\n#[test]\nfn second_test() {}\n\nfn actual_implementation() {}\n\nmod m {\n    #[test]\n    fn inner_test() {}\n\n    #[test]\n    fn inner_two() {}\n}\n";
        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);
        let attr_only: Vec<_> = chunks.iter().filter(|c| is_attribute_only(c)).collect();
        assert!(
            attr_only.is_empty(),
            "attribute-only chunks: {attr_only:#?}"
        );
        for (name, start, end) in [
            ("fn first_test", 1, 2),
            ("fn second_test", 4, 5),
            ("fn inner_test", 10, 11),
            ("fn inner_two", 13, 14),
        ] {
            let c = chunks
                .iter()
                .find(|c| c.content.contains(name))
                .unwrap_or_else(|| panic!("no chunk holds {name}: {chunks:#?}"));
            assert!(
                c.content.trim_start().starts_with("#[test]"),
                "{name} chunk must begin with its attribute: {c:#?}"
            );
            assert_eq!((c.start_line, c.end_line), (start, end), "{name}: {c:#?}");
        }
    }

    #[test]
    fn rust_multiline_attribute_stays_with_the_declaration() {
        let source = "use std::io;\n\n#[cfg(any(\n    unix,\n    windows\n))]\nfn f() {}\n";
        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);
        let f = chunks.iter().find(|c| c.content.contains("fn f")).unwrap();
        assert!(f.content.starts_with("#[cfg(any("), "{f:#?}");
        assert_eq!((f.start_line, f.end_line), (3, 7));
        let u = chunks
            .iter()
            .find(|c| c.content.contains("use std::io"))
            .unwrap();
        assert_eq!(
            u.content.trim(),
            "use std::io;",
            "use line stays its own gap"
        );
    }

    #[test]
    fn rust_stray_comment_and_use_gaps_are_still_kept() {
        let source = "use std::fmt;\n\n// stray note\n\n#[test]\nfn t() {}\n\n/// doc\nfn d() {}\n";
        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);
        assert!(chunks.iter().any(|c| c.content.contains("use std::fmt")));
        assert!(chunks.iter().any(|c| c.content.contains("// stray note")));
        let d = chunks.iter().find(|c| c.content.contains("fn d")).unwrap();
        assert!(
            d.content.starts_with("/// doc"),
            "doc comment behaves as before: {d:#?}"
        );
        assert!(chunks.iter().all(|c| !is_attribute_only(c)));
    }

    #[test]
    fn expand_doc_does_not_bridge_many_blank_lines() {
        // 4 blank lines between doc comment and node — should NOT expand
        let source = "/// Orphaned doc.\n\n\n\n\nfn foo() {}\n";
        let lines: Vec<&str> = source.lines().collect();
        let expanded = expand_doc_comment_start(&lines, 5, &["///"]);
        assert_eq!(expanded, 5, "should not bridge 4 blank lines");
    }

    // ---------- Recursive inner-node extraction ----------

    #[test]
    fn recursive_impl_block_extracts_methods() {
        // Build an impl block with 3 methods, each large enough that the whole
        // impl exceeds chunk_size but individual methods fit within it.
        let mut source = String::from("struct Foo;\n\nimpl Foo {\n");
        // method1 — 8 lines
        source.push_str("    /// First method.\n    fn method1(&self) -> i32 {\n");
        for i in 0..6 {
            source.push_str(&format!("        let _x{} = {};\n", i, i));
        }
        source.push_str("    }\n");
        // method2 — 8 lines
        source.push_str("    /// Second method.\n    fn method2(&self) -> i32 {\n");
        for i in 0..6 {
            source.push_str(&format!("        let _y{} = {};\n", i, i));
        }
        source.push_str("    }\n");
        // method3 — 8 lines
        source.push_str("    /// Third method.\n    fn method3(&self) -> i32 {\n");
        for i in 0..6 {
            source.push_str(&format!("        let _z{} = {};\n", i, i));
        }
        source.push_str("    }\n}\n");

        // chunk_size = 200 forces recursion into the impl (total ~700+ chars)
        // but each individual method (~120 chars) fits within it.
        let chunks = split_file(&source, "rust", Path::new("test.rs"), 200);

        // Expect: 1 gap chunk (struct Foo), 1 header chunk (impl Foo {), 3 method chunks.
        let header = chunks
            .iter()
            .find(|c| c.content.contains("impl Foo"))
            .expect("should have an impl Foo header chunk");
        assert!(
            !header.content.contains("fn method1"),
            "header chunk should not include method bodies"
        );

        let m1 = chunks
            .iter()
            .find(|c| c.content.contains("fn method1"))
            .expect("method1 chunk");
        let m2 = chunks
            .iter()
            .find(|c| c.content.contains("fn method2"))
            .expect("method2 chunk");
        let m3 = chunks
            .iter()
            .find(|c| c.content.contains("fn method3"))
            .expect("method3 chunk");

        // Each method chunk should be distinct (no cross-contamination).
        assert!(
            !m1.content.contains("fn method2"),
            "m1 should not contain m2"
        );
        assert!(
            !m2.content.contains("fn method3"),
            "m2 should not contain m3"
        );
        assert!(
            !m3.content.contains("fn method1"),
            "m3 should not contain m1"
        );

        // Doc comments should be captured per method.
        assert!(
            m1.content.contains("/// First method"),
            "m1 should include its doc"
        );
        assert!(
            m2.content.contains("/// Second method"),
            "m2 should include its doc"
        );
        assert!(
            m3.content.contains("/// Third method"),
            "m3 should include its doc"
        );

        // Line numbers must be file-level (not relative to the impl block).
        // struct Foo + blank + impl Foo { = 3 lines before the first method.
        // method1 doc starts at line 4 (1-indexed) after struct+blank+impl.
        assert!(
            m1.start_line > 3,
            "method1 start_line {} should be > 3 (file-level, not impl-relative)",
            m1.start_line
        );
    }

    #[test]
    fn recursive_class_extracts_methods_python() {
        let mut source = String::from("import os\n\nclass MyService:\n");
        source.push_str("    # Process items.\n    def process(self, items):\n");
        for i in 0..8 {
            source.push_str(&format!("        item_{} = items[{}]\n", i, i));
        }
        source.push_str("        return items\n");
        source.push_str("    # Validate input.\n    def validate(self, data):\n");
        for i in 0..8 {
            source.push_str(&format!("        val_{} = data.get('{}')\n", i, i));
        }
        source.push_str("        return True\n");

        // chunk_size = 200 forces recursion into the class.
        let chunks = split_file(&source, "python", Path::new("service.py"), 200);

        let process = chunks.iter().find(|c| c.content.contains("def process"));
        let validate = chunks.iter().find(|c| c.content.contains("def validate"));

        assert!(process.is_some(), "should have a process chunk");
        assert!(validate.is_some(), "should have a validate chunk");

        let process = process.unwrap();
        let validate = validate.unwrap();
        assert!(
            !process.content.contains("def validate"),
            "process chunk should not contain validate"
        );
        assert!(
            process.content.contains("# Process items"),
            "process chunk should include its comment"
        );
        assert!(
            validate.content.contains("# Validate input"),
            "validate chunk should include its comment"
        );
    }

    #[test]
    fn recursive_falls_back_when_no_inner_types() {
        // Go has inner_node_types = [] so a large function must fall back to sub_split_node.
        let mut source = String::from("package main\n\n// BigFunc does a lot.\nfunc BigFunc() {\n");
        for i in 0..60 {
            source.push_str(&format!("\tx{} := {}\n", i, i));
        }
        source.push_str("}\n");

        let chunks = split_file(&source, "go", Path::new("big.go"), 300);

        // Should be sub-split (multiple chunks), each with the signature prefix.
        assert!(
            chunks.len() > 1,
            "large Go func should be sub-split, got {} chunks",
            chunks.len()
        );
        // The leading "package main" gap chunk doesn't carry the function signature —
        // only the BigFunc sub-split chunks do. Filter to those and verify.
        let func_chunks: Vec<_> = chunks
            .iter()
            .filter(|c| c.content.contains("func BigFunc"))
            .collect();
        assert!(
            func_chunks.len() > 1,
            "large Go func should produce multiple sub-chunks with signature prefix, got {}",
            func_chunks.len()
        );
    }

    #[test]
    fn recursive_impl_inner_doc_comments_included() {
        // Doc comments on inner methods must be captured in the method chunks,
        // not left behind in the header or lost entirely.
        let mut source = String::from("impl Calculator {\n");
        source.push_str("    /// Adds a and b.\n    /// Returns the sum.\n");
        source.push_str("    fn add(&self, a: i32, b: i32) -> i32 {\n");
        for i in 0..12 {
            source.push_str(&format!("        let _step{} = {};\n", i, i));
        }
        source.push_str("        a + b\n    }\n");
        source.push_str("    /// Subtracts b from a.\n");
        source.push_str("    fn sub(&self, a: i32, b: i32) -> i32 {\n");
        for i in 0..12 {
            source.push_str(&format!("        let _step{} = {};\n", i, i));
        }
        source.push_str("        a - b\n    }\n}\n");

        let chunks = split_file(&source, "rust", Path::new("calc.rs"), 250);

        let add_chunk = chunks
            .iter()
            .find(|c| c.content.contains("fn add"))
            .expect("add chunk");
        assert!(
            add_chunk.content.contains("/// Adds a and b"),
            "add chunk should include first doc line"
        );
        assert!(
            add_chunk.content.contains("/// Returns the sum"),
            "add chunk should include second doc line"
        );

        let sub_chunk = chunks
            .iter()
            .find(|c| c.content.contains("fn sub"))
            .expect("sub chunk");
        assert!(
            sub_chunk.content.contains("/// Subtracts b from a"),
            "sub chunk should include its doc"
        );
    }

    #[test]
    fn chunk_overlap_removed_from_ast_paths() {
        // Verify that gap chunks between functions contain no duplicate content
        // (overlap = 0, so no lines from one chunk should appear in the next).
        let source = concat!(
            "use std::io;\n",
            "use std::fmt;\n",
            "\n",
            "fn foo() {\n    let x = 1;\n}\n",
            "\n",
            "fn bar() {\n    let y = 2;\n}\n",
        );

        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);

        // With zero overlap and small source, each declaration is its own chunk.
        // The gap (use statements) should appear exactly once.
        let gap_chunks: Vec<_> = chunks
            .iter()
            .filter(|c| c.content.contains("use std::io"))
            .collect();
        assert_eq!(
            gap_chunks.len(),
            1,
            "use statements should appear in exactly one chunk, not duplicated by overlap"
        );
    }
    /// The inner-node recursion used to be handed the whole file with
    /// `prev_end` reset to 0, so its leading-gap branch re-emitted every line
    /// before the container and its trailing-gap branch re-emitted every line
    /// after it. Both are already chunked by the outer call.
    /// See `docs/issues/archive/2026-08-06-ast-chunker-recursion-duplicates-leading-gap.md`.
    #[test]
    fn container_recursion_does_not_duplicate_lines_outside_the_container() {
        let source = concat!(
            "use std::io;\n",
            "use std::fmt;\n",
            "\n",
            "impl Store {\n",
            "    fn alpha(&self) -> usize {\n        41\n    }\n",
            "\n",
            "    fn beta(&self) -> usize {\n        42\n    }\n",
            "}\n",
            "\n",
            "fn tail_marker() -> usize {\n    99\n}\n",
        );

        let chunks = split_file(source, "rust", Path::new("test.rs"), 4000);
        let count = |needle: &str| chunks.iter().filter(|c| c.content.contains(needle)).count();

        assert_eq!(
            count("use std::io"),
            1,
            "leading imports must not be re-emitted by the container recursion; chunks: {chunks:#?}"
        );
        assert_eq!(
            count("fn tail_marker"),
            1,
            "the fn AFTER the container must not be re-emitted by the recursion's \
                 trailing-gap branch; chunks: {chunks:#?}"
        );
    }

    #[test]
    fn ast_split_bash_two_functions() {
        let source = "foo() {\n  echo foo\n}\n\nbar() {\n  echo bar\n}\n";
        let chunks = split_file(source, "bash", Path::new("script.sh"), 4000);
        // Two functions → at least 2 chunks (one per function)
        assert!(
            chunks.len() >= 2,
            "expected at least 2 chunks for a 2-function bash script, got {}",
            chunks.len()
        );
        assert!(chunks.iter().any(|c| c.content.contains("foo")));
        assert!(chunks.iter().any(|c| c.content.contains("bar")));
    }

    #[test]
    fn extract_signature_rust_fn() {
        let s = extract_signature("pub fn foo(x: i32) -> Result<String> {");
        assert_eq!(s, "pub fn foo(x: i32) -> Result<String>");
    }

    #[test]
    fn extract_signature_python_def() {
        let s = extract_signature("def bar(self, token: str) -> bool:");
        assert_eq!(s, "def bar(self, token: str) -> bool");
    }

    #[test]
    fn extract_signature_arrow_fn() {
        let s = extract_signature("const foo = (x) => {");
        assert_eq!(s, "const foo = (x)");
    }

    #[test]
    fn extract_signature_truncates_at_100_chars() {
        let long = "pub fn a_very_long_name_with_lots_of_generic_parameters<T: Clone + Send + Sync + Debug + Display + PartialEq>(x: T) -> Result<T> {";
        let s = extract_signature(long);
        assert!(
            s.chars().count() <= 100,
            "expected <=100 chars, got {}: {s}",
            s.chars().count()
        );
    }

    #[test]
    fn extract_signature_no_block_start() {
        let s = extract_signature("pub const X: i32 = 5;");
        assert_eq!(s, "pub const X: i32 = 5;");
    }

    #[test]
    fn kind_keyword_rust_function() {
        assert_eq!(kind_keyword_for_node("rust", "function_item"), Some("fn"));
    }

    #[test]
    fn kind_keyword_rust_struct() {
        assert_eq!(kind_keyword_for_node("rust", "struct_item"), Some("struct"));
    }

    #[test]
    fn kind_keyword_rust_impl() {
        assert_eq!(kind_keyword_for_node("rust", "impl_item"), Some("impl"));
    }

    #[test]
    fn kind_keyword_python_class() {
        assert_eq!(
            kind_keyword_for_node("python", "class_definition"),
            Some("class")
        );
    }

    #[test]
    fn kind_keyword_python_async() {
        assert_eq!(
            kind_keyword_for_node("python", "async_function_definition"),
            Some("async def")
        );
    }

    #[test]
    fn kind_keyword_typescript_method() {
        assert_eq!(
            kind_keyword_for_node("typescript", "method_definition"),
            Some("method")
        );
    }

    #[test]
    fn kind_keyword_unknown_returns_none() {
        assert_eq!(kind_keyword_for_node("rust", "weird_node"), None);
        assert_eq!(kind_keyword_for_node("klingon", "function_item"), None);
    }

    #[test]
    fn metadata_header_top_level_rust_fn() {
        let h = build_metadata_header(
            "src/foo.rs",
            &[],
            Some("fn"),
            Some("foo"),
            Some("fn foo(x: i32)"),
        );
        assert_eq!(h.as_deref(), Some("src/foo.rs :: fn foo(x: i32)"));
    }

    #[test]
    fn metadata_header_rust_method_in_impl() {
        let h = build_metadata_header(
            "src/embed/index.rs",
            &["impl IndexStore"],
            Some("fn"),
            Some("build_index"),
            Some("fn build_index(force: bool)"),
        );
        assert_eq!(
            h.as_deref(),
            Some("src/embed/index.rs :: impl IndexStore :: fn build_index(force: bool)")
        );
    }

    #[test]
    fn metadata_header_struct_no_signature() {
        let h = build_metadata_header("src/foo.rs", &[], Some("struct"), Some("Bar"), None);
        assert_eq!(h.as_deref(), Some("src/foo.rs :: struct Bar"));
    }

    #[test]
    fn metadata_header_gap_file_only() {
        let h = build_metadata_header("src/foo.rs", &[], None, None, None);
        assert_eq!(h.as_deref(), Some("src/foo.rs"));
    }

    #[test]
    fn metadata_header_container_only() {
        let h = build_metadata_header("src/foo.rs", &["impl Bar"], None, None, None);
        assert_eq!(h.as_deref(), Some("src/foo.rs :: impl Bar"));
    }

    #[test]
    fn metadata_header_kind_without_signature_uses_name() {
        let h = build_metadata_header("src/foo.rs", &[], Some("fn"), Some("bar"), None);
        assert_eq!(h.as_deref(), Some("src/foo.rs :: fn bar"));
    }

    #[test]
    fn metadata_header_name_only_no_kind_no_sig() {
        let h = build_metadata_header("src/foo.rs", &[], None, Some("orphan_name"), None);
        assert_eq!(h.as_deref(), Some("src/foo.rs :: orphan_name"));
    }

    #[test]
    fn metadata_header_nested_container() {
        let h = build_metadata_header(
            "src/x.rs",
            &["mod inner", "impl Foo"],
            Some("fn"),
            Some("baz"),
            Some("fn baz()"),
        );
        assert_eq!(
            h.as_deref(),
            Some("src/x.rs :: mod inner :: impl Foo :: fn baz()")
        );
    }

    #[test]
    fn split_file_rust_populates_metadata_headers() {
        use std::path::Path;
        let src = r#"
pub fn top_level() {
    println!("hi");
}

pub struct MyStore;

impl MyStore {
    pub fn build(&self) {
        // body
    }
}
"#;
        let chunks = split_file(src, "rust", Path::new("src/mystore.rs"), 4000);

        // Find chunk containing top_level
        let top = chunks
            .iter()
            .find(|c| c.content.contains("top_level"))
            .expect("top_level chunk");
        let meta = top.metadata.as_deref().expect("top_level has metadata");
        assert!(meta.contains("src/mystore.rs"), "meta missing path: {meta}");
        assert!(meta.contains("fn"), "meta missing kind fn: {meta}");
        assert!(meta.contains("top_level"), "meta missing name: {meta}");

        // build method should carry the impl container in its header
        let build = chunks
            .iter()
            .find(|c| c.content.contains("fn build"))
            .expect("build chunk");
        let bmeta = build.metadata.as_deref().expect("build has metadata");
        assert!(
            bmeta.contains("impl MyStore"),
            "build metadata missing impl container: {bmeta}"
        );
        assert!(
            bmeta.contains("fn") && bmeta.contains("build"),
            "build metadata incomplete: {bmeta}"
        );
    }

    #[test]
    fn split_file_signature_skips_doc_comments() {
        use std::path::Path;
        // Function with a multi-line doc comment — the signature should come
        // from the `pub fn` line, not the `///` lines. Regression guard for
        // the `expanded_start` vs `node.start_line` bug.
        let src = r#"
/// Compute the answer.
/// A second line of documentation.
pub fn compute(x: i32) -> i32 {
    x + 1
}
"#;
        let chunks = split_file(src, "rust", Path::new("src/math.rs"), 4000);
        let chunk = chunks
            .iter()
            .find(|c| c.content.contains("pub fn compute"))
            .expect("compute chunk");
        let meta = chunk.metadata.as_deref().expect("metadata present");
        assert!(
            meta.contains("compute"),
            "signature missing symbol name: {meta}"
        );
        assert!(
            !meta.contains("///"),
            "doc comment leaked into signature: {meta}"
        );
        assert!(
            !meta.contains("Compute the answer"),
            "doc body leaked into signature: {meta}"
        );
    }

    #[test]
    fn inner_method_signature_skips_doc_comments() {
        use std::path::Path;
        // Inner method inside an impl block — regression guard for the
        // collect_inner_nodes bug where start_line was stored as the
        // doc-comment-expanded row, causing signature extraction to read
        // the `///` line instead of the `fn …` line.
        let src = r#"
pub struct Foo;

impl Foo {
    /// Compute the answer.
    /// A second line of documentation.
    pub fn compute(&self, x: i32) -> i32 {
        x + 1
    }
}
"#;
        let chunks = split_file(src, "rust", Path::new("src/foo.rs"), 4000);
        let chunk = chunks
            .iter()
            .find(|c| c.content.contains("pub fn compute"))
            .expect("compute chunk");
        let meta = chunk.metadata.as_deref().expect("metadata present");
        assert!(
            meta.contains("compute"),
            "signature missing symbol name: {meta}"
        );
        assert!(
            !meta.contains("///"),
            "doc comment leaked into inner-method signature: {meta}"
        );
        assert!(
            !meta.contains("Compute the answer"),
            "doc body leaked into inner-method signature: {meta}"
        );
    }

    fn rc(content: &str, start_line: usize, end_line: usize, meta: &str) -> RawChunk {
        RawChunk {
            content: content.to_string(),
            start_line,
            end_line,
            metadata: Some(meta.to_string()),
        }
    }

    #[test]
    fn coalesce_merges_contiguous_small_declarations() {
        let chunks = vec![
            rc("    A,", 2, 2, "f.rs :: enum E :: A"),
            rc("    B,", 3, 3, "f.rs :: enum E :: B"),
            rc("    C,", 4, 4, "f.rs :: enum E :: C"),
        ];
        let out = coalesce_small_chunks(chunks, 250, 3000, Some("f.rs :: enum E".into()), "f.rs");
        assert_eq!(out.len(), 1, "three tiny members should merge: {out:#?}");
        // The load-bearing invariant: merged content is byte-identical to joining
        // the covered source lines, so the line span and the content never drift.
        assert_eq!(out[0].content, "    A,\n    B,\n    C,");
        assert_eq!(out[0].start_line, 2);
        assert_eq!(out[0].end_line, 4);
        assert_eq!(out[0].metadata.as_deref(), Some("f.rs :: enum E"));
    }

    #[test]
    fn coalesce_leaves_a_lone_small_declaration_alone() {
        let chunks = vec![rc("    A,", 2, 2, "f.rs :: enum E :: A")];
        let out = coalesce_small_chunks(chunks, 250, 3000, Some("f.rs :: enum E".into()), "f.rs");
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].metadata.as_deref(),
            Some("f.rs :: enum E :: A"),
            "a run of one keeps its own symbol metadata"
        );
    }

    #[test]
    fn coalesce_never_merges_a_gap_chunk() {
        // Every decomposed container is bracketed by gap chunks: a leading one
        // covering everything before the first inner node, and the closing brace.
        // Absorbing either swallows the declaration's own metadata header.
        let chunks = vec![
            rc("impl Foo {", 1, 1, "f.rs"),
            rc("    fn a(&self) {}", 2, 2, "f.rs :: impl Foo :: fn a"),
            rc("}", 3, 3, "f.rs"),
        ];
        let out = coalesce_small_chunks(chunks, 250, 3000, Some("f.rs :: impl Foo".into()), "f.rs");
        assert_eq!(out.len(), 3, "gap chunks must not be absorbed: {out:#?}");
        assert_eq!(
            out[1].metadata.as_deref(),
            Some("f.rs :: impl Foo :: fn a"),
            "the declaration must keep its own symbol metadata"
        );
    }

    #[test]
    fn a_container_closing_brace_is_not_a_chunk_of_its_own() {
        use std::path::Path;
        // A container with inner nodes is always decomposed, so its closing line is
        // left over as the trailing gap. A chunk with no letter or digit is embedded
        // as its metadata header alone, and that header is the file path for a gap. Its
        // vector is then a hub for every query that names the file: in the live index
        // 1,173 of 140,438 chunks were a bare `}`, and 6 of 16 results of three
        // unrelated searches were one.
        let source = "struct S;\n\nimpl S {\n    fn a(&self) -> u32 {\n        1\n    }\n\n    fn b(&self) -> u32 {\n        2\n    }\n}\n";
        let chunks = split_file(source, "rust", Path::new("src/s.rs"), 4000);
        let bare: Vec<&RawChunk> = chunks
            .iter()
            .filter(|c| !c.content.chars().any(char::is_alphanumeric))
            .collect();
        assert!(
            bare.is_empty(),
            "a chunk with no letter or digit carries no meaning: {bare:#?}"
        );
        // The fix must drop only the brace: both methods stay searchable.
        for needle in ["fn a(", "fn b("] {
            assert!(
                chunks.iter().any(|c| c.content.contains(needle)),
                "`{needle}` lost from every chunk: {chunks:#?}"
            );
        }
    }

    #[test]
    fn coalesce_stops_a_run_at_the_size_ceiling() {
        let body = "x".repeat(40);
        let chunks = vec![
            rc(&body, 1, 1, "f.rs :: s :: a"),
            rc(&body, 2, 2, "f.rs :: s :: b"),
            rc(&body, 3, 3, "f.rs :: s :: c"),
        ];
        // Ceiling 100 admits two (40 + 1 + 40 = 81) but not three (81 + 1 + 40 = 122).
        let out = coalesce_small_chunks(chunks, 250, 100, Some("f.rs :: s".into()), "f.rs");
        assert_eq!(out.len(), 2, "the ceiling should split the run: {out:#?}");
        assert_eq!(out[0].end_line, 2);
        assert_eq!(out[1].start_line, 3);
    }

    #[test]
    fn coalesce_breaks_a_run_on_a_line_gap() {
        let chunks = vec![
            rc("    A,", 2, 2, "f.rs :: enum E :: A"),
            rc("    C,", 9, 9, "f.rs :: enum E :: C"),
        ];
        let out = coalesce_small_chunks(chunks, 250, 3000, Some("f.rs :: enum E".into()), "f.rs");
        assert_eq!(
            out.len(),
            2,
            "non-contiguous chunks must not merge — joining them would not \
             reproduce the source lines: {out:#?}"
        );
    }

    #[test]
    fn tiny_inner_declarations_coalesce_end_to_end() {
        use std::path::Path;
        // Each method is far below AST_CHUNK_MIN; without the floor every one
        // becomes its own embedding vector.
        let src = r#"
impl Tiny {
    fn a(&self) {
        ()
    }
    fn b(&self) {
        ()
    }
    fn c(&self) {
        ()
    }
}
"#;
        let chunks = split_file(src, "rust", Path::new("src/tiny.rs"), 4000);
        let merged = chunks
            .iter()
            .find(|c| c.content.contains("fn a") && c.content.contains("fn c"))
            .unwrap_or_else(|| panic!("tiny methods should share one chunk: {chunks:#?}"));
        assert_eq!(
            merged.metadata.as_deref(),
            Some("src/tiny.rs :: impl Tiny"),
            "merged runs carry container-level metadata"
        );
    }

    #[test]
    fn single_method_impl_keeps_per_symbol_metadata() {
        use std::path::Path;
        // Regression guard: coalescing once absorbed the bracketing gap chunks
        // into the lone method's run, emitting one whole-file chunk labelled
        // `file :: impl Solo` with `fn only` in no metadata header at all.
        let src = r#"
impl Solo {
    pub fn only(&self) {
        ()
    }
}
"#;
        let chunks = split_file(src, "rust", Path::new("src/solo.rs"), 4000);
        let m = chunks
            .iter()
            .find(|c| c.content.contains("pub fn only"))
            .unwrap_or_else(|| panic!("method chunk missing: {chunks:#?}"));
        let meta = m.metadata.as_deref().expect("metadata present");
        assert!(
            meta.contains("only"),
            "symbol name lost from header: {meta}"
        );
        assert!(
            m.end_line - m.start_line < 5,
            "method chunk swallowed the whole file: lines {}-{}",
            m.start_line,
            m.end_line
        );
    }
}
