//! Decision anchors: a target (a code symbol, a markdown heading section, or a whole file) and the
//! hash of its text. The hash shows later whether the code a decision rests on changed. Parsing a
//! target, cutting its text out of a file's text and hashing it are pure. Reading the file, and
//! comparing the stored hash with the current one, belong to the callers, except at write time:
//! [`prepare`] is the one function here that touches the checkout (git and the read door), because
//! a hash may be written only for a file that is committed as it is.

use std::fmt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::librarian::preview::headings;
use crate::markdown::prompt_markers::{is_segment_name, segment_text, SegmentLookup};
use crate::symbol_model::SymbolInfo;

pub mod document;
mod prepare;
pub use prepare::{prepare, prepare_exact, prepare_with_notes, PrepareError, PreparedAnchors};

pub mod drift;

/// The frontmatter key that holds a decision's anchor items.
pub const KEY_ANCHORS: &str = "anchors";

/// The marker between a target and its hash in a rendered anchor item.
const HASH_MARK: &str = " sha256:";

/// Granularity scope of an anchor (`full`, `signature`, `contract`, `proof`).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum AnchorScope {
    #[default]
    Full,
    Signature,
    Contract,
    Proof,
}

impl AnchorScope {
    pub fn as_str(self) -> &'static str {
        match self {
            AnchorScope::Full => "full",
            AnchorScope::Signature => "signature",
            AnchorScope::Contract => "contract",
            AnchorScope::Proof => "proof",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "full" => Some(AnchorScope::Full),
            "signature" => Some(AnchorScope::Signature),
            "contract" => Some(AnchorScope::Contract),
            "proof" => Some(AnchorScope::Proof),
            _ => None,
        }
    }
}

/// What an anchor points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorTarget {
    /// A code symbol, by the name path the symbol extractor gives it (`S/new`), with optional
    /// granularity scope (`@signature`, `@contract`, `@proof`; defaults to `Full`).
    Symbol {
        path: String,
        name_path: String,
        scope: AnchorScope,
    },
    /// A markdown heading section, by the heading's text.
    Heading { path: String, heading: String },
    /// A named segment of a markdown file (`<!-- @seg name -->`), by the segment's name.
    Segment { path: String, name: String },
    /// A whole file.
    File { path: String },
}

impl AnchorTarget {
    /// The file the target lives in.
    pub fn path(&self) -> &str {
        match self {
            AnchorTarget::Symbol { path, .. }
            | AnchorTarget::Heading { path, .. }
            | AnchorTarget::Segment { path, .. }
            | AnchorTarget::File { path } => path,
        }
    }

    /// Canonical kind stored in `derived.db`'s `anchor.kind` column.
    pub fn kind(&self) -> &'static str {
        match self {
            AnchorTarget::Symbol { .. } => "symbol",
            AnchorTarget::Heading { .. } => "heading",
            AnchorTarget::Segment { .. } => "segment",
            AnchorTarget::File { .. } => "file",
        }
    }

    /// Target fragment stored in `derived.db`'s `anchor.target_fragment` column (`None` for whole
    /// file; `@name` for segments so segment and heading fragments in one `.md` file never collide).
    pub fn fragment(&self) -> Option<String> {
        match self {
            AnchorTarget::File { .. } => None,
            AnchorTarget::Symbol { name_path, .. } => Some(name_path.clone()),
            AnchorTarget::Heading { heading, .. } => Some(heading.clone()),
            AnchorTarget::Segment { name, .. } => Some(format!("@{name}")),
        }
    }

    /// Granularity scope stored in `derived.db`'s `anchor.anchor_scope` column.
    pub fn scope(&self) -> AnchorScope {
        match self {
            AnchorTarget::Symbol { scope, .. } => *scope,
            AnchorTarget::Heading { .. }
            | AnchorTarget::Segment { .. }
            | AnchorTarget::File { .. } => AnchorScope::Full,
        }
    }
}

impl fmt::Display for AnchorTarget {
    /// The form [`parse_target`] reads: `path#name_path`, `path#name_path@scope`, `path.md#heading`,
    /// `path.md#@segment` or `path`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnchorTarget::Symbol {
                path,
                name_path,
                scope,
            } => match scope {
                AnchorScope::Full => write!(f, "{path}#{name_path}"),
                _ => write!(f, "{path}#{name_path}@{}", scope.as_str()),
            },
            AnchorTarget::Heading { path, heading } => write!(f, "{path}#{heading}"),
            AnchorTarget::Segment { path, name } => write!(f, "{path}#@{name}"),
            AnchorTarget::File { path } => write!(f, "{path}"),
        }
    }
}

/// Why a target could not be parsed or its text could not be cut out (`Unparsable`: the file's text
/// did not parse, so the file is at fault, not the target). Lines are 1-indexed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorError {
    BadForm(String),
    NoGrammar {
        path: String,
    },
    Unparsable {
        path: String,
        why: String,
    },
    SymbolNotFound {
        name_path: String,
    },
    SymbolAmbiguous {
        path: String,
        name_path: String,
        lines: Vec<u32>,
        candidates: Vec<String>,
    },
    HeadingNotFound {
        heading: String,
    },
    HeadingAmbiguous {
        heading: String,
        lines: Vec<usize>,
    },
    SegmentNotFound {
        name: String,
    },
    SegmentAmbiguous {
        name: String,
        lines: Vec<usize>,
    },
}

impl fmt::Display for AnchorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnchorError::BadForm(why) => write!(f, "bad anchor target: {why}"),
            AnchorError::NoGrammar { path } => write!(
                f,
                "cannot anchor a symbol in `{path}`: no symbol grammar for this file type \
                 (anchor the whole file with `{path}`)"
            ),
            AnchorError::Unparsable { path, why } => {
                write!(
                    f,
                    "cannot cut a symbol out of `{path}`: the file does not parse: {why}"
                )
            }
            AnchorError::SymbolNotFound { name_path } => {
                write!(f, "symbol `{name_path}` not found in the file")
            }
            AnchorError::SymbolAmbiguous {
                path,
                name_path,
                lines,
                candidates,
            } => {
                if candidates.is_empty() {
                    let has_anon_iife = name_path.split('/').any(|seg| seg == "<function>");
                    if has_anon_iife {
                        write!(
                            f,
                            "symbol `{name_path}` is ambiguous: defined at lines {} (they share \
                             one name path; anchor the whole file with `{path}`)",
                            join_lines(lines)
                        )
                    } else {
                        write!(
                            f,
                            "symbol `{name_path}` is ambiguous: defined at lines {}",
                            join_lines(lines)
                        )
                    }
                } else if candidates.iter().all(|c| c == &candidates[0]) {
                    write!(
                        f,
                        "symbol `{name_path}` is ambiguous: matches `{}` at lines {} (they share \
                         one name path; anchor the whole file with `{path}`)",
                        candidates[0],
                        join_lines(lines)
                    )
                } else {
                    let matches = candidates
                        .iter()
                        .zip(lines.iter())
                        .map(|(cand, line)| format!("`{cand}` (line {line})"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    write!(f, "symbol `{name_path}` is ambiguous: matches {matches}")
                }
            }
            AnchorError::HeadingNotFound { heading } => {
                write!(f, "heading `{heading}` not found in the file")
            }
            AnchorError::HeadingAmbiguous { heading, lines } => write!(
                f,
                "heading `{heading}` is ambiguous: found at lines {}",
                join_lines(lines)
            ),
            AnchorError::SegmentNotFound { name } => {
                write!(
                    f,
                    "segment `{name}` not found in the file (a heading whose text starts with \
                     `@` cannot be anchored by name: anchor the whole file)"
                )
            }
            AnchorError::SegmentAmbiguous { name, lines } => write!(
                f,
                "segment `{name}` is ambiguous: its `@seg` marker is on lines {}",
                join_lines(lines)
            ),
        }
    }
}

impl std::error::Error for AnchorError {}

fn join_lines<T: fmt::Display>(lines: &[T]) -> String {
    lines
        .iter()
        .map(|l| l.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Parse `path`, `path#name_path`, `path.md#heading` or `path.md#@segment`. The text is split at
/// the first `#`; a `.md` path with a fragment is a heading, or a segment when the fragment starts
/// with `@` (the name after it must satisfy [`is_segment_name`]), any other path with a fragment is
/// a symbol, no `#` is the whole file. A heading whose text starts with `@` has no name form (anchor
/// the whole file). A `./`, a doubled `/` or an inner `/./` in the path is dropped: one file, one spelling.
pub fn parse_target(s: &str) -> Result<AnchorTarget, AnchorError> {
    let (path, fragment) = match s.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (s, None),
    };
    if path.is_empty() {
        return Err(AnchorError::BadForm(format!("`{s}` has an empty path")));
    }
    if path.starts_with('/') || Path::new(path).is_absolute() {
        return Err(AnchorError::BadForm(format!(
            "`{path}` is absolute; use a path relative to the project root"
        )));
    }
    if path.split('/').any(|c| c == "..") {
        return Err(AnchorError::BadForm(format!(
            "`{path}` has a `..` component"
        )));
    }
    if path.chars().any(char::is_whitespace) {
        return Err(AnchorError::BadForm(format!(
            "`{path}` has whitespace in the path"
        )));
    }
    let path = path
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect::<Vec<_>>()
        .join("/");
    if path.is_empty() {
        return Err(AnchorError::BadForm(format!("`{s}` has an empty path")));
    }
    match fragment {
        None => Ok(AnchorTarget::File { path }),
        Some(f) if f.trim().is_empty() => Err(AnchorError::BadForm(format!(
            "`{s}` has an empty fragment after `#`"
        ))),
        Some(f) if path.ends_with(".md") && f.trim().starts_with('@') => {
            let name = &f.trim()[1..];
            if !is_segment_name(name) {
                return Err(AnchorError::BadForm(format!(
                    "`{s}` is not a segment: after `#@` write lowercase letters and digits, words joined by `-` \
                     (`{path}#@name`); a heading whose text starts with `@` cannot be anchored \
                     by name (anchor the whole file with `{path}`)"
                )));
            }
            Ok(AnchorTarget::Segment {
                path,
                name: name.to_string(),
            })
        }
        Some(f) if path.ends_with(".md") => Ok(AnchorTarget::Heading {
            path,
            heading: f.trim().to_string(),
        }),
        Some(f) => {
            let trimmed = f.trim();
            if let Some((base, suffix)) = trimmed.rsplit_once('@') {
                let base = base.trim();
                if !base.is_empty() {
                    let Some(scope) = AnchorScope::parse(suffix) else {
                        return Err(AnchorError::BadForm(format!(
                            "`{s}` has unknown anchor scope `@{suffix}` (expected `@full`, `@signature`, `@contract` or `@proof`)"
                        )));
                    };
                    return Ok(AnchorTarget::Symbol {
                        path,
                        name_path: base.to_string(),
                        scope,
                    });
                }
            }
            Ok(AnchorTarget::Symbol {
                path,
                name_path: trimmed.to_string(),
                scope: AnchorScope::Full,
            })
        }
    }
}

/// A target and the hash of its text when the anchor was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub target: AnchorTarget,
    pub hash: String,
}

impl Anchor {
    /// The frontmatter list item: `<target> sha256:<64 hex>`.
    pub fn render(&self) -> String {
        format!("{}{HASH_MARK}{}", self.target, self.hash)
    }

    /// Inverse of [`Anchor::render`]: split at the last ` sha256:`. `None` when the item has no
    /// hash, the hash is not 64 lowercase hex digits, or the target does not parse.
    pub fn parse(item: &str) -> Option<Anchor> {
        let (target, hash) = item.trim().rsplit_once(HASH_MARK)?;
        if hash.len() != 64 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return None;
        }
        Some(Anchor {
            target: parse_target(target).ok()?,
            hash: hash.to_string(),
        })
    }
}

/// The text a hash is taken over: line ends are unified (see [`unify_line_ends`]), trailing
/// whitespace on each line is dropped, and trailing blank lines are dropped.
pub fn normalise(text: &str) -> String {
    let unified = unify_line_ends(text);
    let lines: Vec<&str> = unified.split('\n').map(str::trim_end).collect();
    lines.join("\n").trim_end().to_string()
}

/// `\r\n` and a lone `\r` both become `\n`, so the cut and the hash see one line model.
fn unify_line_ends(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Lowercase hex SHA-256 of `normalise(text)`.
pub fn hash_text(text: &str) -> String {
    hex::encode(Sha256::digest(normalise(text).as_bytes()))
}

/// The text of `target` inside `source`, which is the text of the target's file. The line ends of
/// `source` are unified first, so symbol and heading cuts, and the hash of what they return, see
/// one line model whatever the file's line ends are. The text returned has `\n` line ends.
pub fn target_text(source: &str, target: &AnchorTarget) -> Result<String, AnchorError> {
    Source::new(source).cut(target)
}

/// The text of one file, ready to cut targets out of: line ends unified once, and the file parsed
/// at most once however many symbol targets are cut from it. One `Source` serves the targets of
/// one file.
pub struct Source {
    text: String,
    symbols: std::cell::OnceCell<Result<Vec<SymbolInfo>, String>>,
    #[cfg(test)]
    parses: std::cell::Cell<u32>,
}

impl Source {
    pub fn new(text: &str) -> Source {
        Source {
            text: unify_line_ends(text),
            symbols: std::cell::OnceCell::new(),
            #[cfg(test)]
            parses: std::cell::Cell::new(0),
        }
    }

    /// The text of `target` in this file, as [`target_text`] cuts it (exact symbol matching only,
    /// so verifying stored anchors never silently rebinds a removed top-level symbol to a nested
    /// member of the same name).
    pub fn cut(&self, target: &AnchorTarget) -> Result<String, AnchorError> {
        match target {
            AnchorTarget::File { .. } => Ok(self.text.clone()),
            AnchorTarget::Symbol {
                path, name_path, ..
            } => self
                .symbol_text(path, name_path, false)
                .map(|(_, text)| text),
            AnchorTarget::Heading { heading, .. } => heading_text(&self.text, heading),
            AnchorTarget::Segment { name, .. } => segment_cut(&self.text, name),
        }
    }

    /// Resolve `target` at anchor-creation time (`prepare`): like [`Self::cut`], except that a
    /// symbol bare name or trailing segment suffix that uniquely matches a nested symbol in the
    /// file (e.g. `helper` matching `<function>/helper` inside a file-level IIFE) resolves to that
    /// symbol and returns the canonical [`AnchorTarget`] carrying its full `name_path`.
    pub(crate) fn resolve_cut(
        &self,
        target: &AnchorTarget,
    ) -> Result<(AnchorTarget, String), AnchorError> {
        match target {
            AnchorTarget::Symbol {
                path,
                name_path,
                scope,
            } => {
                let (canonical, text) = self.symbol_text(path, name_path, true)?;
                let resolved = match canonical {
                    Some(canonical_name_path) => AnchorTarget::Symbol {
                        path: path.clone(),
                        name_path: canonical_name_path,
                        scope: *scope,
                    },
                    None => target.clone(),
                };
                Ok((resolved, text))
            }
            _ => self.cut(target).map(|text| (target.clone(), text)),
        }
    }

    #[cfg(test)]
    fn parses(&self) -> u32 {
        self.parses.get()
    }

    fn symbol_text(
        &self,
        path: &str,
        name_path: &str,
        allow_suffix: bool,
    ) -> Result<(Option<String>, String), AnchorError> {
        let file = Path::new(path);
        let has_grammar = crate::ast::detect_language(file)
            .is_some_and(crate::ast::parser::supports_symbol_extraction);
        if !has_grammar {
            return Err(AnchorError::NoGrammar {
                path: path.to_string(),
            });
        }
        let source = self.text.as_str();
        let parsed = self.symbols.get_or_init(|| {
            #[cfg(test)]
            self.parses.set(self.parses.get() + 1);
            crate::ast::extract_anchorable_symbols_from_text(source, file)
                .map_err(|e| e.to_string())
        });
        let symbols = match parsed {
            Ok(symbols) => symbols,
            Err(why) => {
                return Err(AnchorError::Unparsable {
                    path: path.to_string(),
                    why: why.clone(),
                })
            }
        };
        let mut found = Vec::new();
        collect_named(symbols, name_path, &mut found);
        let plain = without_impl_qualifiers(name_path);
        if found.is_empty() && plain != name_path {
            // `symbols` prints a method of a trait impl as `impl Trait for Type/method`, and the AST
            // extractor names it `Type/method`: read the printed form as the type it is about.
            collect_named(symbols, &plain, &mut found);
        }
        let mut resolved_via_suffix = false;
        if allow_suffix && found.is_empty() {
            // At anchor-creation time, a bare name (or trailing path suffix) resolves when it
            // uniquely matches a nested symbol in the file — e.g. `helper` matching
            // `<function>/helper` inside a file-level IIFE. When several nested symbols share that
            // suffix, refuse and name every match.
            collect_by_suffix(symbols, &plain, &mut found);
            resolved_via_suffix = !found.is_empty();
        }
        match found.as_slice() {
            [] => Err(AnchorError::SymbolNotFound {
                name_path: name_path.to_string(),
            }),
            // `SymbolInfo` lines are 0-indexed and inclusive at both ends.
            [(matched_np, start, end)] => {
                let text = source
                    .lines()
                    .skip(*start as usize)
                    .take(end.saturating_sub(*start) as usize + 1)
                    .collect::<Vec<_>>()
                    .join("\n");
                let canonical = resolved_via_suffix.then(|| (*matched_np).to_string());
                Ok((canonical, text))
            }
            many => {
                let lines = many.iter().map(|(_, start, _)| start + 1).collect();
                let candidates = if many.iter().any(|(np, _, _)| *np != name_path) {
                    many.iter().map(|(np, _, _)| (*np).to_string()).collect()
                } else {
                    Vec::new()
                };
                Err(AnchorError::SymbolAmbiguous {
                    path: path.to_string(),
                    name_path: name_path.to_string(),
                    lines,
                    candidates,
                })
            }
        }
    }
}

/// `name_path` with each `impl Type` or `impl Trait for Type` segment read as `Type`: the shape
/// the AST extractor gives a method of an impl block. A path without such a segment is unchanged.
fn without_impl_qualifiers(name_path: &str) -> String {
    name_path
        .split('/')
        .map(|segment| match segment.strip_prefix("impl ") {
            Some(rest) => rest.rsplit_once(" for ").map_or(rest, |(_, ty)| ty),
            None => segment,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Collect `(name_path, start_line, end_line)` of every symbol, children included, named `name_path`.
fn collect_named<'a>(
    symbols: &'a [SymbolInfo],
    name_path: &str,
    out: &mut Vec<(&'a str, u32, u32)>,
) {
    for s in symbols {
        if s.name_path == name_path {
            out.push((&s.name_path, s.start_line, s.end_line));
        }
        collect_named(&s.children, name_path, out);
    }
}

/// Collect `(name_path, start_line, end_line)` of every nested symbol whose `name_path` ends with
/// `/{suffix}` (full path-segment suffix, never a partial identifier).
fn collect_by_suffix<'a>(
    symbols: &'a [SymbolInfo],
    suffix: &str,
    out: &mut Vec<(&'a str, u32, u32)>,
) {
    if suffix.is_empty() {
        return;
    }
    for s in symbols {
        if s.name_path
            .strip_suffix(suffix)
            .is_some_and(|prefix| prefix.ends_with('/'))
        {
            out.push((&s.name_path, s.start_line, s.end_line));
        }
        collect_by_suffix(&s.children, suffix, out);
    }
}

/// The text of segment `name`: the lines after its `@seg` marker up to the segment's end, `\n`
/// line ends (`source` is already unified).
fn segment_cut(source: &str, name: &str) -> Result<String, AnchorError> {
    match segment_text(source, name) {
        Ok(text) => Ok(text.to_string()),
        Err(SegmentLookup::NotFound) => Err(AnchorError::SegmentNotFound {
            name: name.to_string(),
        }),
        Err(SegmentLookup::Ambiguous(lines)) => Err(AnchorError::SegmentAmbiguous {
            name: name.to_string(),
            lines,
        }),
    }
}

fn heading_text(source: &str, heading: &str) -> Result<String, AnchorError> {
    let all = headings::parse(source);
    let wanted = heading.trim();
    let matches: Vec<&headings::Heading> = all.iter().filter(|h| h.text == wanted).collect();
    match matches.as_slice() {
        [] => Err(AnchorError::HeadingNotFound {
            heading: heading.to_string(),
        }),
        [h] => {
            // `Heading::line` is 1-indexed; the section ends before the next heading of the same
            // level or higher (a smaller or equal `level`), or at the end of the text.
            let start = h.line - 1;
            let end = all
                .iter()
                .find(|n| n.line > h.line && n.level <= h.level)
                .map(|n| n.line - 1);
            let lines = source.lines().skip(start);
            let section: Vec<&str> = match end {
                Some(end) => lines.take(end - start).collect(),
                None => lines.collect(),
            };
            Ok(section.join("\n"))
        }
        many => Err(AnchorError::HeadingAmbiguous {
            heading: heading.to_string(),
            lines: many.iter().map(|h| h.line).collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RS: &str = "fn alpha() {\n    1\n}\n\nfn beta() {\n    2\n}\n\nstruct S;\nimpl S {\n    fn new() -> S { S }\n}\n";

    #[test]
    fn many_symbol_targets_of_one_file_share_one_parse() {
        let source = Source::new(RS);
        for (name, body) in [
            ("alpha", "fn alpha() {\n    1\n}"),
            ("beta", "fn beta() {\n    2\n}"),
            ("S/new", "    fn new() -> S { S }"),
        ] {
            let t = parse_target(&format!("src/x.rs#{name}")).unwrap();
            assert_eq!(source.cut(&t).unwrap(), body);
        }
        let missing = parse_target("src/x.rs#nope").unwrap();
        assert!(matches!(
            source.cut(&missing),
            Err(AnchorError::SymbolNotFound { .. })
        ));
        assert_eq!(source.parses(), 1, "one file is parsed once");
    }

    #[test]
    fn a_change_in_the_anchored_symbol_changes_its_hash_and_a_change_elsewhere_does_not() {
        let t = parse_target("src/x.rs#alpha").unwrap();
        let h0 = hash_text(&target_text(RS, &t).unwrap());
        let other = RS.replace("    2\n", "    3\n");
        assert_eq!(hash_text(&target_text(&other, &t).unwrap()), h0);
        let mine = RS.replace("    1\n", "    9\n");
        assert_ne!(hash_text(&target_text(&mine, &t).unwrap()), h0);
    }

    #[test]
    fn crlf_and_trailing_whitespace_do_not_change_the_hash() {
        let t = parse_target("src/x.rs#alpha").unwrap();
        let crlf = RS.replace('\n', "\r\n").replace("    1", "    1   ");
        assert_eq!(
            hash_text(&target_text(&crlf, &t).unwrap()),
            hash_text(&target_text(RS, &t).unwrap())
        );
    }

    #[test]
    fn a_method_is_found_by_its_name_path() {
        assert!(target_text(RS, &parse_target("src/x.rs#S/new").unwrap())
            .unwrap()
            .contains("fn new"));
    }

    #[test]
    fn a_renamed_symbol_is_not_found() {
        let e = target_text(
            &RS.replace("alpha", "gamma"),
            &parse_target("src/x.rs#alpha").unwrap(),
        )
        .unwrap_err();
        assert!(matches!(e, AnchorError::SymbolNotFound { .. }));
    }

    // mutation: look a name path up as written, never reading `impl Trait for Type` as `Type`.
    #[test]
    fn a_method_named_as_symbols_prints_it_is_found_by_its_type() {
        let src = "struct S;\ntrait T { fn go(&self); }\nimpl T for S {\n    fn go(&self) {}\n}\nimpl S {\n    fn new() -> S { S }\n}\n";
        let plain = target_text(src, &parse_target("src/x.rs#S/go").unwrap()).unwrap();
        for printed in ["src/x.rs#impl T for S/go", "src/x.rs#impl S/new"] {
            let t = parse_target(printed).unwrap();
            let got = target_text(src, &t).unwrap_or_else(|e| panic!("{printed}: {e}"));
            assert!(got.contains("fn "), "{printed}: {got}");
        }
        assert_eq!(
            target_text(src, &parse_target("src/x.rs#impl T for S/go").unwrap()).unwrap(),
            plain
        );
        // A name that is neither form stays not found.
        let e = target_text(src, &parse_target("src/x.rs#impl T for S/nope").unwrap()).unwrap_err();
        assert!(matches!(e, AnchorError::SymbolNotFound { .. }), "{e}");
    }

    #[test]
    fn two_symbols_with_one_name_path_are_ambiguous_and_name_both_lines() {
        let two = "struct S;\nimpl S { fn new() -> S { S } }\nimpl S { fn new() -> S { S } }\n";
        let e = target_text(two, &parse_target("src/x.rs#S/new").unwrap()).unwrap_err();
        assert!(matches!(e, AnchorError::SymbolAmbiguous { ref lines, .. } if lines.len() == 2));
    }

    #[test]
    fn a_heading_section_runs_to_the_next_heading_of_its_level_or_higher() {
        let md = "# T\n\n## A\n\na\n\n### A1\n\nx\n\n## B\n\nb\n";
        let s = target_text(md, &parse_target("d/x.md#A").unwrap()).unwrap();
        assert!(s.contains("A1") && s.contains('x') && !s.contains("## B"));
    }

    #[test]
    fn a_typescript_data_const_can_be_anchored() {
        // 2026-12-13-an-anchor-cannot-name-a-typescript-data-const-the-ast
        let ts = "export const SYSTEM = \"b\";\nexport function f() { return 1; }\n";
        let s = target_text(ts, &parse_target("src/p.ts#SYSTEM").unwrap()).unwrap();
        assert_eq!(s, "export const SYSTEM = \"b\";");
    }

    #[test]
    fn a_symbol_fragment_on_a_file_with_no_grammar_is_refused() {
        assert!(matches!(
            target_text("x", &parse_target("a.txt#f").unwrap()).unwrap_err(),
            AnchorError::NoGrammar { .. }
        ));
    }

    #[test]
    fn a_file_that_does_not_parse_is_named_and_not_called_a_bad_target() {
        let e = AnchorError::Unparsable {
            path: "src/x.rs".into(),
            why: "tree-sitter parse failed".into(),
        };
        let text = e.to_string();
        assert!(
            text.contains("`src/x.rs`") && text.contains("does not parse"),
            "{text}"
        );
        assert!(!text.contains("bad anchor target"), "{text}");
    }

    #[test]
    fn an_item_renders_and_parses_back() {
        let a = Anchor {
            target: parse_target("src/x.rs#S/new").unwrap(),
            hash: "a".repeat(64),
        };
        assert_eq!(Anchor::parse(&a.render()), Some(a.clone()));
        assert_eq!(
            a.render(),
            format!("src/x.rs#S/new sha256:{}", "a".repeat(64))
        );
        assert_eq!(Anchor::parse("src/x.rs sha256:XYZ"), None);
    }

    #[test]
    fn bad_target_forms_are_refused() {
        for s in ["", "#f", "src/x.rs#", "/abs.rs", "../up.rs", "a b.rs"] {
            assert!(parse_target(s).is_err(), "{s}");
        }
    }

    // Beyond the brief: pins the line base and the extent of a cut, which the tests above cannot
    // see (they only compare hashes).
    #[test]
    fn a_symbol_is_cut_by_zero_indexed_inclusive_lines() {
        let t = parse_target("src/x.rs#beta").unwrap();
        assert_eq!(target_text(RS, &t).unwrap(), "fn beta() {\n    2\n}");
        let t = parse_target("src/x.rs#S/new").unwrap();
        assert_eq!(target_text(RS, &t).unwrap(), "    fn new() -> S { S }");
    }

    #[test]
    fn an_ambiguous_symbol_reports_one_indexed_lines() {
        let two = "struct S;\nimpl S { fn new() -> S { S } }\nimpl S { fn new() -> S { S } }\n";
        let e = target_text(two, &parse_target("src/x.rs#S/new").unwrap()).unwrap_err();
        assert_eq!(
            e,
            AnchorError::SymbolAmbiguous {
                path: "src/x.rs".into(),
                name_path: "S/new".into(),
                lines: vec![2, 3],
                candidates: vec![],
            }
        );
    }

    #[test]
    fn a_heading_section_is_cut_exactly_and_the_last_runs_to_the_end() {
        let md = "# T\n\n## A\n\na\n\n### A1\n\nx\n\n## B\n\nb\n";
        let a = target_text(md, &parse_target("d/x.md#A").unwrap()).unwrap();
        assert_eq!(a, "## A\n\na\n\n### A1\n\nx\n");
        let b = target_text(md, &parse_target("d/x.md#B").unwrap()).unwrap();
        assert_eq!(b, "## B\n\nb");
    }

    #[test]
    fn heading_errors_name_the_heading_and_its_lines() {
        let md = "## A\n\n## A\n";
        let t = parse_target("d/x.md#A").unwrap();
        let e = target_text(md, &t).unwrap_err();
        assert_eq!(
            e,
            AnchorError::HeadingAmbiguous {
                heading: "A".into(),
                lines: vec![1, 3]
            }
        );
        assert!(e.to_string().contains("`A`"));
        let e = target_text(md, &parse_target("d/x.md#Z").unwrap()).unwrap_err();
        assert!(matches!(e, AnchorError::HeadingNotFound { .. }));
        assert!(e.to_string().contains("`Z`"));
    }

    #[test]
    fn target_forms_pick_the_variant_and_display_gives_the_form_back() {
        assert!(matches!(
            parse_target("d/x.md#My Heading").unwrap(),
            AnchorTarget::Heading { .. }
        ));
        assert!(matches!(
            parse_target("src/x.rs#S/new").unwrap(),
            AnchorTarget::Symbol { .. }
        ));
        assert!(matches!(
            parse_target("src/x.rs").unwrap(),
            AnchorTarget::File { .. }
        ));
        assert_eq!(
            parse_target("a.md#@iron-law-1").unwrap(),
            AnchorTarget::Segment {
                path: "a.md".into(),
                name: "iron-law-1".into()
            }
        );
        assert!(matches!(
            parse_target("a.md#Heading").unwrap(),
            AnchorTarget::Heading { .. }
        ));
        for s in [
            "d/x.md#My Heading",
            "src/x.rs#S/new",
            "src/x.rs",
            "a.md#@iron-law-1",
        ] {
            assert_eq!(parse_target(s).unwrap().to_string(), s);
        }
        assert_eq!(parse_target("src/x.rs#a").unwrap().path(), "src/x.rs");
        assert_eq!(parse_target("a.md#@b").unwrap().path(), "a.md");
    }

    #[test]
    fn a_segment_fragment_that_breaks_the_name_rule_is_a_bad_form_not_a_heading() {
        for s in ["a.md#@", "a.md#@Bad", "a.md#@a_b", "a.md#@-a", "a.md#@ x"] {
            assert!(
                matches!(parse_target(s), Err(AnchorError::BadForm(_))),
                "{s}: {:?}",
                parse_target(s)
            );
        }
    }

    #[test]
    fn the_refusals_of_an_at_fragment_say_a_heading_starting_with_at_cannot_be_anchored_by_name() {
        // A `.md#@...` fragment is a segment, so a heading whose text starts with `@` has no
        // name form: both refusals say so and name the way out.
        let bad = parse_target("a.md#@Bad").unwrap_err().to_string();
        let missing = target_text(SEGS, &parse_target("p.md#@c").unwrap())
            .unwrap_err()
            .to_string();
        for text in [bad, missing] {
            assert!(
                text.contains("heading whose text starts with `@` cannot be anchored by name")
                    && text.contains("anchor the whole file"),
                "{text}"
            );
        }
    }

    #[test]
    fn a_spaced_at_fragment_is_the_segment_and_a_second_hash_is_a_bad_form() {
        assert_eq!(
            parse_target("a.md# @x").unwrap(),
            AnchorTarget::Segment {
                path: "a.md".into(),
                name: "x".into()
            }
        );
        assert_eq!(parse_target("a.md# @x").unwrap().to_string(), "a.md#@x");
        assert!(matches!(
            parse_target("a.md#@x#y"),
            Err(AnchorError::BadForm(_))
        ));
    }

    #[test]
    fn a_segment_ends_at_an_end_marker_or_at_a_surface_marker() {
        // The `source.md` shape: segments inside a surface, closed by `@end`, then prose, then
        // the next surface.
        let source = "<!-- @surface one -->\n<!-- @seg a -->\nA\n<!-- @end -->\nprose\n\
                      <!-- @surface two -->\n<!-- @seg b -->\nB\n<!-- @end -->\n";
        let a = target_text(source, &parse_target("s.md#@a").unwrap()).unwrap();
        assert_eq!(a, "A\n");
        let b = target_text(source, &parse_target("s.md#@b").unwrap()).unwrap();
        assert_eq!(b, "B\n");
        // A segment closed by the next `@surface` line, with no `@end` between.
        let open = "<!-- @seg a -->\nA\n<!-- @surface two -->\nmid\n<!-- @seg b -->\nB\n";
        let a = target_text(open, &parse_target("s.md#@a").unwrap()).unwrap();
        assert_eq!(a, "A\n");
    }

    #[test]
    fn a_hash_at_fragment_on_a_file_that_is_not_markdown_stays_a_symbol() {
        assert_eq!(
            parse_target("src/x.rs#@thing").unwrap(),
            AnchorTarget::Symbol {
                path: "src/x.rs".into(),
                name_path: "@thing".into(),
                scope: AnchorScope::Full,
            }
        );
    }

    #[test]
    fn symbol_anchor_scopes_parse_round_trip_and_reject_unknown_scopes() {
        for (raw, want_scope, rendered) in [
            ("src/foo.rs#bar", AnchorScope::Full, "src/foo.rs#bar"),
            ("src/foo.rs#bar@full", AnchorScope::Full, "src/foo.rs#bar"),
            (
                "src/foo.rs#bar@signature",
                AnchorScope::Signature,
                "src/foo.rs#bar@signature",
            ),
            (
                "src/foo.rs#S/new@contract",
                AnchorScope::Contract,
                "src/foo.rs#S/new@contract",
            ),
            (
                "src/foo.rs#inv@proof",
                AnchorScope::Proof,
                "src/foo.rs#inv@proof",
            ),
        ] {
            let target = parse_target(raw).unwrap();
            assert_eq!(target.scope(), want_scope, "{raw}");
            assert_eq!(target.kind(), "symbol", "{raw}");
            assert_eq!(target.to_string(), rendered, "{raw}");
            let anchor = Anchor {
                target: target.clone(),
                hash: "b".repeat(64),
            };
            assert_eq!(Anchor::parse(&anchor.render()), Some(anchor), "{raw}");
        }

        for bad in ["src/foo.rs#bar@bogus", "src/foo.rs#bar@"] {
            let err = parse_target(bad).unwrap_err().to_string();
            assert!(err.contains("unknown anchor scope"), "{bad}: {err}");
        }
    }

    const SEGS: &str = "<!-- @seg a -->\nA\n<!-- @seg b -->\nB\n";

    #[test]
    fn segment_cut_returns_the_segment_text() {
        let b = target_text(SEGS, &parse_target("p.md#@b").unwrap()).unwrap();
        assert_eq!(b, "B\n");
        let a = target_text(SEGS, &parse_target("p.md#@a").unwrap()).unwrap();
        assert_eq!(a, "A\n");
        let e = target_text(SEGS, &parse_target("p.md#@c").unwrap()).unwrap_err();
        assert_eq!(e, AnchorError::SegmentNotFound { name: "c".into() });
        assert!(e.to_string().contains("`c`"), "{e}");
    }

    #[test]
    fn a_segment_is_cut_and_hashed_alike_over_any_line_end() {
        let t = parse_target("p.md#@b").unwrap();
        let crlf = SEGS.replace('\n', "\r\n");
        let cr = SEGS.replace('\n', "\r");
        let want = hash_text(&target_text(SEGS, &t).unwrap());
        assert_eq!(hash_text(&target_text(&crlf, &t).unwrap()), want);
        assert_eq!(hash_text(&target_text(&cr, &t).unwrap()), want);
    }

    #[test]
    fn a_name_that_opens_two_segments_is_ambiguous_and_names_both_marker_lines() {
        let two = "<!-- @seg a -->\nA\n<!-- @seg a -->\nA2\n";
        let e = target_text(two, &parse_target("p.md#@a").unwrap()).unwrap_err();
        assert_eq!(
            e,
            AnchorError::SegmentAmbiguous {
                name: "a".into(),
                lines: vec![1, 3]
            }
        );
        let text = e.to_string();
        assert!(text.contains("`a`") && text.contains("1, 3"), "{text}");
    }

    #[test]
    fn a_segment_anchor_drifts_only_when_its_segment_changes() {
        let t = parse_target("p.md#@a").unwrap();
        let h0 = hash_text(&target_text(SEGS, &t).unwrap());
        let other = SEGS.replace("B\n", "B2\n");
        assert_eq!(hash_text(&target_text(&other, &t).unwrap()), h0);
        let mine = SEGS.replace("A\n", "A2\n");
        assert_ne!(hash_text(&target_text(&mine, &t).unwrap()), h0);
    }

    #[test]
    fn a_segment_item_renders_and_parses_back() {
        let a = Anchor {
            target: parse_target("p.md#@iron-law-1").unwrap(),
            hash: "a".repeat(64),
        };
        assert_eq!(
            a.render(),
            format!("p.md#@iron-law-1 sha256:{}", "a".repeat(64))
        );
        assert_eq!(Anchor::parse(&a.render()), Some(a));
    }

    #[test]
    fn a_heading_still_cuts_when_the_file_also_holds_segment_markers() {
        let md = "<!-- @seg a -->\n## H\n\nbody\n";
        let h = target_text(md, &parse_target("p.md#H").unwrap()).unwrap();
        assert_eq!(h, "## H\n\nbody");
    }

    #[test]
    fn a_heading_item_with_spaces_round_trips_and_a_whole_file_hashes_its_text() {
        let a = Anchor {
            target: parse_target("d/x.md#My Heading").unwrap(),
            hash: hash_text("body"),
        };
        assert_eq!(Anchor::parse(&a.render()), Some(a));
        let f = parse_target("a.txt").unwrap();
        assert_eq!(target_text("one\ntwo\n", &f).unwrap(), "one\ntwo\n");
        // Known SHA-256 of "abc"
        assert_eq!(
            hash_text("abc\r\n\r\n"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
    #[test]
    fn a_lone_cr_is_a_line_end_like_lf_and_crlf() {
        assert_eq!(normalise("a\rb\r"), "a\nb");
        assert_eq!(hash_text("a\rb\r"), hash_text("a\nb\n"));
        assert_eq!(hash_text("a\r\nb\r\n"), hash_text("a\nb\n"));
        assert_eq!(hash_text("a\r\rb"), hash_text("a\n\nb"));
    }

    #[test]
    fn a_lone_cr_source_is_cut_and_hashed_like_its_lf_version() {
        let cr = RS.replace('\n', "\r");
        for frag in ["src/x.rs#alpha", "src/x.rs#S/new"] {
            let t = parse_target(frag).unwrap();
            assert_eq!(
                hash_text(&target_text(&cr, &t).unwrap()),
                hash_text(&target_text(RS, &t).unwrap()),
                "{frag}"
            );
        }
        let md = "# T\r\r## A\r\ra\r\r### A1\r\rx\r\r## B\r\rb\r";
        let t = parse_target("d/x.md#A").unwrap();
        let s = target_text(md, &t).unwrap();
        assert!(s.contains("A1") && s.contains('x') && !s.contains("## B"));
        assert_eq!(
            hash_text(&s),
            hash_text(&target_text(&md.replace('\r', "\n"), &t).unwrap())
        );
        let f = parse_target("a.txt").unwrap();
        assert_eq!(
            hash_text(&target_text("one\rtwo\r", &f).unwrap()),
            hash_text("one\ntwo\n")
        );
    }

    #[test]
    fn a_function_inside_a_js_file_level_iife_is_anchored_by_bare_name_or_full_path() {
        let js = "(() => {\n    function helper() {\n        return 1;\n    }\n    function other() {\n        return 2;\n    }\n})();\n";
        let bare = parse_target("path/file.js#helper").unwrap();
        let full = parse_target("path/file.js#<function>/helper").unwrap();

        // Prepare-time `resolve_cut` resolves the unique bare name to the canonical full path.
        let (canonical, bare_cut) = Source::new(js).resolve_cut(&bare).unwrap();
        assert_eq!(canonical, full);
        let full_cut = target_text(js, &full).unwrap();
        assert_eq!(
            bare_cut,
            "    function helper() {\n        return 1;\n    }"
        );
        assert_eq!(bare_cut, full_cut);

        // Editing another function inside the same IIFE does not change `helper`'s hash;
        // editing `helper` does.
        let other_edited = js.replace("return 2;", "return 20;");
        assert_eq!(
            hash_text(&target_text(&other_edited, &canonical).unwrap()),
            hash_text(&bare_cut)
        );
        let helper_edited = js.replace("return 1;", "return 99;");
        assert_ne!(
            hash_text(&target_text(&helper_edited, &canonical).unwrap()),
            hash_text(&bare_cut)
        );

        // `<function>/helper` round-trips cleanly through `Anchor::render` and `Anchor::parse`.
        let rendered = Anchor {
            target: full.clone(),
            hash: hash_text(&full_cut),
        };
        assert_eq!(Anchor::parse(&rendered.render()), Some(rendered));
    }

    #[test]
    fn exact_target_text_does_not_silently_rebind_removed_top_level_symbol_to_nested_method() {
        // If a spec is anchored to top-level `src/a.rs#run` and `src/a.rs` also has
        // `impl S { fn run() {} }`, deleting top-level `run` MUST report `SymbolNotFound`
        // rather than silently rebinding to `S/run`.
        let after_delete = "struct S;\nimpl S {\n    fn run() {}\n}\n";
        let stored = parse_target("src/a.rs#run").unwrap();
        let err = target_text(after_delete, &stored).unwrap_err();
        assert_eq!(
            err,
            AnchorError::SymbolNotFound {
                name_path: "run".into()
            }
        );
        // Exact full name path still cuts `S/run`.
        let method = parse_target("src/a.rs#S/run").unwrap();
        assert_eq!(
            target_text(after_delete, &method).unwrap(),
            "    fn run() {}"
        );
    }

    #[test]
    fn an_ambiguous_bare_name_refuses_and_lists_candidate_name_paths() {
        let named_scopes = "(function first() {\n    function helper() { return 1; }\n})();\n(function second() {\n    function helper() { return 2; }\n})();\n";
        let err = Source::new(named_scopes)
            .resolve_cut(&parse_target("path/file.js#helper").unwrap())
            .unwrap_err();
        assert!(
            matches!(err, AnchorError::SymbolAmbiguous { ref lines, .. } if lines == &[2, 5]),
            "{err:?}"
        );
        let msg = err.to_string();
        assert!(
            msg.contains("first/helper") && msg.contains("second/helper"),
            "candidate name paths should be listed: {msg}"
        );

        // Naming one explicitly resolves cleanly.
        let picked = target_text(
            named_scopes,
            &parse_target("path/file.js#second/helper").unwrap(),
        )
        .unwrap();
        assert!(picked.contains("return 2;"), "{picked}");

        // Two anonymous IIFEs defining the same bare name share one name path: refuse and suggest
        // anchoring the whole file instead of listing two identical unselectable paths.
        let anon_scopes = "(() => {\n    function helper() { return 1; }\n})();\n(() => {\n    function helper() { return 2; }\n})();\n";
        let err = Source::new(anon_scopes)
            .resolve_cut(&parse_target("path/file.js#helper").unwrap())
            .unwrap_err();
        assert!(
            matches!(err, AnchorError::SymbolAmbiguous { ref lines, .. } if lines == &[2, 5]),
            "{err:?}"
        );
        let msg = err.to_string();
        assert!(
            msg.contains("<function>/helper")
                && msg.contains("2, 5")
                && msg.contains("anchor the whole file with `path/file.js`"),
            "{msg}"
        );

        // Explicit `path/file.js#<function>/helper` across two anonymous IIFEs gives the same
        // whole-file guidance.
        let explicit_err = target_text(
            anon_scopes,
            &parse_target("path/file.js#<function>/helper").unwrap(),
        )
        .unwrap_err();
        let explicit_msg = explicit_err.to_string();
        assert!(
            explicit_msg.contains("<function>/helper")
                && explicit_msg.contains("2, 5")
                && explicit_msg.contains("anchor the whole file with `path/file.js`"),
            "{explicit_msg}"
        );

        // Trailing `<function>` segment (e.g. `outer/<function>`) also gets the whole-file hint.
        let trailing_msg = AnchorError::SymbolAmbiguous {
            path: "path/file.js".into(),
            name_path: "outer/<function>".into(),
            lines: vec![2, 5],
            candidates: vec![],
        }
        .to_string();
        assert!(
            trailing_msg.contains("outer/<function>")
                && trailing_msg.contains("anchor the whole file with `path/file.js`"),
            "{trailing_msg}"
        );
    }
}
