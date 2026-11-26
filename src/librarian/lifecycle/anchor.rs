//! Decision anchors: a target (a code symbol, a markdown heading section, or a whole file) and the
//! hash of its text. The hash shows later whether the code a decision rests on changed. Parsing a
//! target, cutting its text out of a file's text and hashing it are pure. Reading the file, and
//! comparing the stored hash with the current one, belong to the callers, except at write time:
//! [`prepare`] is the one function here that touches the checkout (git and the read door), because
//! a hash may be written only for a file that is committed as it is.

use std::fmt;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::scan::git;
use crate::librarian::preview::headings;
use crate::librarian::read_door;
use crate::lsp::symbols::SymbolInfo;
use crate::util::gitignore::{build_root_gitignore, is_machine_local};

/// The frontmatter key that holds a decision's anchor items.
pub const KEY_ANCHORS: &str = "anchors";

/// The marker between a target and its hash in a rendered anchor item.
const HASH_MARK: &str = " sha256:";

/// What an anchor points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorTarget {
    /// A code symbol, by the name path the symbol extractor gives it (`S/new`).
    Symbol { path: String, name_path: String },
    /// A markdown heading section, by the heading's text.
    Heading { path: String, heading: String },
    /// A whole file.
    File { path: String },
}

impl AnchorTarget {
    /// The file the target lives in.
    pub fn path(&self) -> &str {
        match self {
            AnchorTarget::Symbol { path, .. }
            | AnchorTarget::Heading { path, .. }
            | AnchorTarget::File { path } => path,
        }
    }
}

impl fmt::Display for AnchorTarget {
    /// The form [`parse_target`] reads: `path#name_path`, `path.md#heading` or `path`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnchorTarget::Symbol { path, name_path } => write!(f, "{path}#{name_path}"),
            AnchorTarget::Heading { path, heading } => write!(f, "{path}#{heading}"),
            AnchorTarget::File { path } => write!(f, "{path}"),
        }
    }
}

/// Why a target could not be parsed or its text could not be cut out. Lines are 1-indexed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorError {
    BadForm(String),
    NoGrammar { path: String },
    SymbolNotFound { name_path: String },
    SymbolAmbiguous { name_path: String, lines: Vec<u32> },
    HeadingNotFound { heading: String },
    HeadingAmbiguous { heading: String, lines: Vec<usize> },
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
            AnchorError::SymbolNotFound { name_path } => {
                write!(f, "symbol `{name_path}` not found in the file")
            }
            AnchorError::SymbolAmbiguous { name_path, lines } => write!(
                f,
                "symbol `{name_path}` is ambiguous: defined at lines {}",
                join_lines(lines)
            ),
            AnchorError::HeadingNotFound { heading } => {
                write!(f, "heading `{heading}` not found in the file")
            }
            AnchorError::HeadingAmbiguous { heading, lines } => write!(
                f,
                "heading `{heading}` is ambiguous: found at lines {}",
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

/// Parse `path`, `path#name_path` or `path.md#heading`. The text is split at the first `#`; a
/// `.md` path with a fragment is a heading, any other path with a fragment is a symbol, no `#` is
/// the whole file. A `./`, a doubled `/` or an inner `/./` in the path is dropped: one file, one spelling.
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
        Some(f) if path.ends_with(".md") => Ok(AnchorTarget::Heading {
            path,
            heading: f.trim().to_string(),
        }),
        Some(f) => Ok(AnchorTarget::Symbol {
            path,
            name_path: f.trim().to_string(),
        }),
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
    let source = unify_line_ends(source);
    match target {
        AnchorTarget::File { .. } => Ok(source),
        AnchorTarget::Symbol { path, name_path } => symbol_text(&source, path, name_path),
        AnchorTarget::Heading { heading, .. } => heading_text(&source, heading),
    }
}

fn symbol_text(source: &str, path: &str, name_path: &str) -> Result<String, AnchorError> {
    let file = Path::new(path);
    let has_grammar = crate::ast::detect_language(file)
        .is_some_and(crate::ast::parser::supports_symbol_extraction);
    if !has_grammar {
        return Err(AnchorError::NoGrammar {
            path: path.to_string(),
        });
    }
    let symbols = crate::ast::extract_symbols_from_text(source, file)
        .map_err(|e| AnchorError::BadForm(format!("cannot parse `{path}`: {e}")))?;
    let mut found = Vec::new();
    collect_named(&symbols, name_path, &mut found);
    if found.is_empty() {
        // `symbols` prints a method of a trait impl as `impl Trait for Type/method`, and the AST
        // extractor names it `Type/method`: read the printed form as the type it is about.
        let plain = without_impl_qualifiers(name_path);
        if plain != name_path {
            collect_named(&symbols, &plain, &mut found);
        }
    }
    match found.as_slice() {
        [] => Err(AnchorError::SymbolNotFound {
            name_path: name_path.to_string(),
        }),
        // `SymbolInfo` lines are 0-indexed and inclusive at both ends.
        [(start, end)] => Ok(source
            .lines()
            .skip(*start as usize)
            .take((*end - *start) as usize + 1)
            .collect::<Vec<_>>()
            .join("\n")),
        many => Err(AnchorError::SymbolAmbiguous {
            name_path: name_path.to_string(),
            lines: many.iter().map(|(start, _)| start + 1).collect(),
        }),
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

/// Collect the `(start_line, end_line)` of every symbol, children included, named `name_path`.
fn collect_named(symbols: &[SymbolInfo], name_path: &str, out: &mut Vec<(u32, u32)>) {
    for s in symbols {
        if s.name_path == name_path {
            out.push((s.start_line, s.end_line));
        }
        collect_named(&s.children, name_path, out);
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
/// Why a target could not be turned into an anchor at write time. Every variant carries the
/// target as it was given (`path#name`, `path.md#heading` or `path`), and its text names it, so
/// the message a user sees says which of several targets was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrepareError {
    /// The target does not parse, or its text cannot be cut out of the file (no such symbol or
    /// heading, an ambiguous one, a file type with no symbol grammar).
    Anchor { target: String, error: AnchorError },
    /// The file lies outside the project root: a link whose target is outside. (A path spelled
    /// outside by `..` or an absolute path does not parse: [`PrepareError::Anchor`].)
    Outside { target: String },
    /// `.gitignore` names the file, so it is machine-local and its hash would differ per machine.
    Ignored { target: String },
    /// Git does not track the file.
    Untracked { target: String },
    /// The file differs from `HEAD`, in the working tree or in the index.
    Differs { target: String },
    /// There is no such file.
    Missing { target: String },
    /// The read door refused the file or the OS could not read it.
    Unreadable { target: String, why: String },
    /// Git could not answer (no commit yet, not a checkout, `git` missing).
    Git { target: String, why: String },
}

impl fmt::Display for PrepareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrepareError::Anchor { target, error } => write!(f, "anchor `{target}`: {error}"),
            PrepareError::Outside { target } => write!(
                f,
                "anchor `{target}`: the file is outside the project root; anchor a file inside \
                 the repository"
            ),
            PrepareError::Ignored { target } => write!(
                f,
                "anchor `{target}`: `.gitignore` names the file, so it is machine-local and its \
                 hash would differ on every machine; anchor a tracked file"
            ),
            PrepareError::Untracked { target } => write!(
                f,
                "anchor `{target}`: git does not track the file; commit it first, then anchor it"
            ),
            PrepareError::Differs { target } => write!(
                f,
                "anchor `{target}`: the file differs from HEAD (staged or unstaged changes); \
                 commit it first, so that the hash matches committed code"
            ),
            PrepareError::Missing { target } => {
                write!(f, "anchor `{target}`: the file does not exist")
            }
            PrepareError::Unreadable { target, why } => {
                write!(f, "anchor `{target}`: the file cannot be read: {why}")
            }
            PrepareError::Git { target, why } => {
                write!(f, "anchor `{target}`: git could not check the file: {why}")
            }
        }
    }
}

impl std::error::Error for PrepareError {}

/// Turn `targets` (`path#name_path`, `path.md#heading` or `path`, relative to `root`, the top of a
/// git checkout) into anchors, in order, or refuse the whole call at the first target that cannot
/// be anchored. A target string that repeats an earlier one is dropped (the first stays, order is
/// kept), so one call never writes the same anchor twice. A target is anchored only when the file is committed as it is: tracked, not named
/// by `.gitignore`, inside `root`, and equal to `HEAD` in the working tree and in the index. The
/// hash is of the working-tree text, read through the read door (which also refuses a leaf link:
/// git compares the link's own text, not the text of the file it names), and so equals the hash of
/// the committed text.
///
/// Git runs through the scan's `git` builder, which removes the variables that redirect or reshape
/// git (`GIT_DIR`, `GIT_WORK_TREE`, the pathspec switches), so a caller's environment cannot make
/// the checks answer for another repository.
pub fn prepare(root: &Path, targets: &[String]) -> Result<Vec<Anchor>, PrepareError> {
    let ignore = build_root_gitignore(root);
    let door = read_door::for_project(root);
    let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut seen = std::collections::HashSet::new();
    targets
        .iter()
        // One file spelled two ways is one anchor: the key is the parsed spelling when it parses.
        .filter(|raw| {
            seen.insert(parse_target(raw).map_or_else(|_| (*raw).clone(), |t| t.to_string()))
        })
        .map(|raw| prepare_one(root, &real_root, ignore.as_ref(), &door, raw))
        .collect()
}

fn prepare_one(
    root: &Path,
    real_root: &Path,
    ignore: Option<&ignore::gitignore::Gitignore>,
    door: &read_door::ReadDoor,
    raw: &str,
) -> Result<Anchor, PrepareError> {
    let target_string = || raw.to_string();
    let anchor_error = |error| PrepareError::Anchor {
        target: target_string(),
        error,
    };
    let target = parse_target(raw).map_err(anchor_error)?;
    let path = target.path();
    let full = root.join(path);
    match std::fs::canonicalize(&full) {
        Ok(real) if !real.starts_with(real_root) => {
            return Err(PrepareError::Outside {
                target: target_string(),
            })
        }
        Ok(real) if real.is_dir() => {
            return Err(PrepareError::Unreadable {
                target: target_string(),
                why: "is a directory; an anchor names a file".to_string(),
            })
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(PrepareError::Missing {
                target: target_string(),
            })
        }
        Err(e) => {
            return Err(PrepareError::Unreadable {
                target: target_string(),
                why: e.to_string(),
            })
        }
    }
    if is_machine_local(ignore, path) {
        return Err(PrepareError::Ignored {
            target: target_string(),
        });
    }
    let git_error = |why| PrepareError::Git {
        target: target_string(),
        why,
    };
    if !is_tracked(root, path).map_err(git_error)? {
        return Err(PrepareError::Untracked {
            target: target_string(),
        });
    }
    if differs_from_head(root, path).map_err(git_error)? {
        return Err(PrepareError::Differs {
            target: target_string(),
        });
    }
    let text = door
        .text_for_write(&full)
        .map_err(|e| PrepareError::Unreadable {
            target: target_string(),
            why: e.to_string(),
        })?;
    let cut = target_text(&text, &target).map_err(anchor_error)?;
    Ok(Anchor {
        target,
        hash: hash_text(&cut),
    })
}

/// A literal pathspec for `path`, so a glob character in a file name is not read as a pattern.
fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

/// Whether the index holds the file `path` (a directory is not a file).
fn is_tracked(root: &Path, path: &str) -> Result<bool, String> {
    let mut cmd = git(root);
    cmd.args(["ls-files", "-z", "--cached", "--"])
        .arg(literal(path));
    let out = cmd.output().map_err(|e| format!("cannot run `git`: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .any(|listed| listed == path.as_bytes()))
}

/// Whether the file differs from `HEAD`: in the working tree (`git diff HEAD`) or in the index
/// (`git diff --cached`; an edit staged and then undone in the working tree still counts, since
/// the next commit would publish it).
fn differs_from_head(root: &Path, path: &str) -> Result<bool, String> {
    for staged in [false, true] {
        let mut cmd = git(root);
        cmd.args(["diff", "--quiet", "--no-ext-diff"]);
        if staged {
            cmd.arg("--cached");
        }
        cmd.args(["HEAD", "--"]).arg(literal(path));
        let out = cmd.output().map_err(|e| format!("cannot run `git`: {e}"))?;
        // `--quiet` implies `--exit-code`: 0 is no difference, 1 is a difference.
        match out.status.code() {
            Some(0) => {}
            Some(1) => return Ok(true),
            _ => return Err(String::from_utf8_lossy(&out.stderr).trim().to_string()),
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RS: &str = "fn alpha() {\n    1\n}\n\nfn beta() {\n    2\n}\n\nstruct S;\nimpl S {\n    fn new() -> S { S }\n}\n";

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
    fn a_symbol_fragment_on_a_file_with_no_grammar_is_refused() {
        assert!(matches!(
            target_text("x", &parse_target("a.txt#f").unwrap()).unwrap_err(),
            AnchorError::NoGrammar { .. }
        ));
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
                name_path: "S/new".into(),
                lines: vec![2, 3]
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
        for s in ["d/x.md#My Heading", "src/x.rs#S/new", "src/x.rs"] {
            assert_eq!(parse_target(s).unwrap().to_string(), s);
        }
        assert_eq!(parse_target("src/x.rs#a").unwrap().path(), "src/x.rs");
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
}

#[cfg(test)]
mod prepare_tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    const LIB: &str = "fn alpha() {\n    1\n}\n\nfn beta() {\n    2\n}\n";
    const DUP: &str = "struct S;\nimpl S { fn new() -> S { S } }\nimpl S { fn new() -> S { S } }\n";
    const DOC: &str = "# Title\n\nbody\n\n## Sub\n\nx\n";
    const SMALL: &str = "fn f() {}\n";

    /// `git` for a fixture: the production builder, with the machine's git configuration shut out
    /// (this machine signs commits, and a global ignore file would change what the fixture lists).
    fn hermetic(dir: &Path) -> Command {
        let mut cmd = git(dir);
        cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("XDG_CONFIG_HOME", dir)
            .env("LC_ALL", "C");
        cmd
    }

    fn run_git(dir: &Path, args: &[&str]) {
        let out = hermetic(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A checkout with one commit that holds clean files, then: `dirty.rs` edited and unstaged,
    /// `staged.rs` edited and staged, `revert.rs` edited, staged and edited back (the index
    /// differs from `HEAD`, the file does not), `new.rs` untracked, `ignored.rs` named by
    /// `.gitignore`.
    fn repo() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        run_git(&root, &["-c", "init.defaultBranch=main", "init", "-q"]);
        write(&root, ".gitignore", "ignored.rs\n");
        write(&root, "src/lib.rs", LIB);
        write(&root, "dup.rs", DUP);
        write(&root, "docs/d.md", DOC);
        write(&root, "scripts/g.sh", "echo hi\n");
        write(&root, "notes.txt", "notes\n");
        for f in ["dirty.rs", "staged.rs", "revert.rs"] {
            write(&root, f, SMALL);
        }
        run_git(&root, &["add", "-A"]);
        run_git(&root, &["commit", "-q", "-m", "init"]);
        write(&root, "dirty.rs", "fn f() { 1 }\n");
        write(&root, "staged.rs", "fn f() { 2 }\n");
        write(&root, "revert.rs", "fn f() { 3 }\n");
        run_git(&root, &["add", "staged.rs", "revert.rs"]);
        write(&root, "revert.rs", SMALL);
        write(&root, "new.rs", SMALL);
        write(&root, "ignored.rs", SMALL);
        (tmp, root)
    }

    fn refused(root: &Path, target: &str) -> PrepareError {
        let err = prepare(root, &[target.to_string()])
            .expect_err(&format!("`{target}` should be refused"));
        assert!(
            err.to_string().contains(target),
            "the refusal names the target `{target}`: {err}"
        );
        err
    }

    #[test]
    fn prepare_refuses_a_dirty_an_untracked_an_ignored_and_an_outside_path() {
        let (_tmp, root) = repo();
        for target in ["dirty.rs", "dirty.rs#f", "staged.rs", "revert.rs"] {
            assert!(
                matches!(refused(&root, target), PrepareError::Differs { .. }),
                "{target}"
            );
        }
        assert!(matches!(
            refused(&root, "new.rs"),
            PrepareError::Untracked { .. }
        ));
        assert!(matches!(
            refused(&root, "ignored.rs"),
            PrepareError::Ignored { .. }
        ));
        assert!(matches!(
            refused(&root, "gone.rs#f"),
            PrepareError::Missing { .. }
        ));
        // A path that leaves the root by its spelling.
        for target in ["../outside.rs", "/etc/hostname"] {
            assert!(
                matches!(
                    refused(&root, target),
                    PrepareError::Anchor {
                        error: AnchorError::BadForm(_),
                        ..
                    }
                ),
                "{target}"
            );
        }
        // One bad target refuses the call: nothing is hashed for the good one before it, and the
        // error names the bad one.
        let err = prepare(&root, &["src/lib.rs#alpha".into(), "new.rs".into()]).unwrap_err();
        assert_eq!(
            err,
            PrepareError::Untracked {
                target: "new.rs".into()
            }
        );
    }

    #[test]
    fn prepare_refuses_a_directory_and_says_a_directory_is_why() {
        let (_tmp, root) = repo();
        let err = refused(&root, "src");
        assert!(
            matches!(&err, PrepareError::Unreadable { why, .. } if why.contains("directory")),
            "{err:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn prepare_refuses_a_path_that_leaves_the_root_through_a_link() {
        let (_tmp, root) = repo();
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "f.rs", SMALL);
        std::os::unix::fs::symlink(outside.path(), root.join("link")).unwrap();
        std::os::unix::fs::symlink(root.join("src/lib.rs"), root.join("lib-link.rs")).unwrap();
        run_git(&root, &["add", "lib-link.rs"]);
        run_git(&root, &["commit", "-q", "-m", "link", "--", "lib-link.rs"]);
        assert!(matches!(
            refused(&root, "link/f.rs"),
            PrepareError::Outside { .. }
        ));
        // A leaf link is not read: git compares the link's own text, not the file it names.
        assert!(matches!(
            refused(&root, "lib-link.rs"),
            PrepareError::Unreadable { .. }
        ));
    }

    #[test]
    fn prepare_refuses_a_checkout_with_no_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        run_git(&root, &["-c", "init.defaultBranch=main", "init", "-q"]);
        write(&root, "a.rs", SMALL);
        run_git(&root, &["add", "a.rs"]);
        assert!(matches!(refused(&root, "a.rs"), PrepareError::Git { .. }));
    }

    #[test]
    fn prepare_hashes_a_committed_symbol() {
        let (_tmp, root) = repo();
        let got = prepare(
            &root,
            &[
                "src/lib.rs#alpha".to_string(),
                "docs/d.md#Sub".to_string(),
                "scripts/g.sh".to_string(),
            ],
        )
        .unwrap();
        let want = [
            ("src/lib.rs#alpha", hash_text("fn alpha() {\n    1\n}")),
            ("docs/d.md#Sub", hash_text("## Sub\n\nx")),
            ("scripts/g.sh", hash_text("echo hi\n")),
        ];
        assert_eq!(got.len(), want.len());
        for (anchor, (target, hash)) in got.iter().zip(want) {
            assert_eq!(anchor.target.to_string(), target);
            assert_eq!(anchor.hash, hash, "{target}");
            assert_eq!(Anchor::parse(&anchor.render()).as_ref(), Some(anchor));
        }
        assert_eq!(prepare(&root, &[]).unwrap(), Vec::new());
    }

    // mutation: pass a `./` or `//` spelling on to git, which does not match it as a literal pathspec
    // (the file then reads as untracked).
    #[test]
    fn prepare_reads_a_dot_or_doubled_slash_spelling_as_the_plain_path() {
        let (_tmp, root) = repo();
        let plain = prepare(&root, &["src/lib.rs#alpha".to_string()]).unwrap();
        for spelled in [
            "./src/lib.rs#alpha",
            "src//lib.rs#alpha",
            "src/./lib.rs#alpha",
        ] {
            let got =
                prepare(&root, &[spelled.to_string()]).unwrap_or_else(|e| panic!("{spelled}: {e}"));
            assert_eq!(got, plain, "{spelled}");
            assert_eq!(got[0].target.to_string(), "src/lib.rs#alpha", "{spelled}");
        }
        // Two spellings of one file are one anchor, the first spelling's place kept.
        let got = prepare(
            &root,
            &["./scripts/g.sh".to_string(), "scripts/g.sh".to_string()],
        )
        .unwrap();
        assert_eq!(got.len(), 1, "{got:?}");
        // A path that is only dots and slashes names nothing.
        assert!(matches!(
            parse_target("./").unwrap_err(),
            AnchorError::BadForm(_)
        ));
    }

    #[test]
    fn prepare_drops_a_repeated_target_and_keeps_the_first_and_the_order() {
        let (_tmp, root) = repo();
        let targets: Vec<String> = [
            "scripts/g.sh",
            "src/lib.rs#alpha",
            "scripts/g.sh",
            "src/lib.rs#alpha",
            "docs/d.md#Sub",
        ]
        .map(String::from)
        .to_vec();
        let got = prepare(&root, &targets).unwrap();
        let named: Vec<String> = got.iter().map(|a| a.target.to_string()).collect();
        assert_eq!(named, ["scripts/g.sh", "src/lib.rs#alpha", "docs/d.md#Sub"]);
    }

    #[test]
    fn every_prepare_error_names_its_full_target() {
        let (_tmp, root) = repo();
        // The cut refusals of `target_text`, whose own texts name no file.
        for (target, what) in [
            ("src/lib.rs#nope", "not found"),
            ("dup.rs#S/new", "ambiguous"),
            ("notes.txt#f", "no symbol grammar"),
            ("docs/d.md#Nope", "not found"),
            ("a b.rs", "whitespace"),
        ] {
            let err = refused(&root, target);
            assert!(matches!(err, PrepareError::Anchor { .. }), "{target}");
            assert!(err.to_string().contains(what), "{target}: {err}");
        }
        // Every variant, built by hand.
        let t = || "src/a b.rs#S/new".to_string();
        let variants = [
            PrepareError::Anchor {
                target: t(),
                error: AnchorError::SymbolNotFound {
                    name_path: "S/new".into(),
                },
            },
            PrepareError::Outside { target: t() },
            PrepareError::Ignored { target: t() },
            PrepareError::Untracked { target: t() },
            PrepareError::Differs { target: t() },
            PrepareError::Missing { target: t() },
            PrepareError::Unreadable {
                target: t(),
                why: "why".into(),
            },
            PrepareError::Git {
                target: t(),
                why: "why".into(),
            },
        ];
        for e in variants {
            assert!(e.to_string().contains("`src/a b.rs#S/new`"), "{e}");
        }
    }
}
