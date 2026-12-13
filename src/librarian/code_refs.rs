//! Which markdown files a tool other than the markdown scanner reads by path (D-R26).
//!
//! D12 (1): a path that code names blocks only a rename (`CodeRefs::code_block`), because code
//! that reads `docs/x.md` by path would break when the file moves. The text of such a file may
//! change; the report lists it, since an edited `include_str!` file changes the binary. A file
//! under a dot directory and a page of an mdBook also block a rewrite of their links
//! (`CodeRefs::rewrite_block`), because another program parses them.
//!
//! Code means a source or configuration blob ([`is_code_evidence`]): data and log files, the
//! audit trail and the subtrees the key space excludes name documents as data, so they block
//! nothing.

use std::collections::{HashMap, HashSet};

use crate::librarian::identity::key::{components, folder_of};
use crate::librarian::identity::key_space::KeySpace;
/// `HEAD`'s non-markdown text blobs, reduced to the markdown paths they name, and the mdBook
/// source trees of `HEAD`.
pub struct CodeRefs {
    /// A normalised repository path to the places (`blob path`, line) whose text names it.
    named: HashMap<String, Vec<(String, u32)>>,
    /// `(normalised src directory, path of the book.toml that names it)`.
    book_srcs: Vec<(String, String)>,
}

impl CodeRefs {
    /// Read the non-markdown blobs of `commit`: those that are UTF-8 with no NUL byte. A symlink
    /// and a submodule are not blobs of text and are skipped. Only a blob that
    /// [`is_code_evidence`] accepts is searched for the paths it names; every `book.toml` names an
    /// mdBook source tree.
    pub fn load(
        repo: &git2::Repository,
        commit: &git2::Commit,
        space: &KeySpace,
    ) -> anyhow::Result<CodeRefs> {
        let tree = commit.tree()?;
        let mut named: HashMap<String, Vec<(String, u32)>> = HashMap::new();
        let mut book_srcs = Vec::new();
        tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
            let is_blob = entry.kind() == Some(git2::ObjectType::Blob);
            let Some(name) = entry
                .name()
                .filter(|_| is_blob && entry.filemode() != LINK_MODE)
            else {
                return git2::TreeWalkResult::Ok;
            };
            let path = format!("{dir}{name}");
            if is_markdown(&path) {
                return git2::TreeWalkResult::Ok;
            }
            let evidence = is_code_evidence(&path, space);
            if !evidence && name != "book.toml" {
                return git2::TreeWalkResult::Ok;
            }
            let Ok(blob) = repo.find_blob(entry.id()) else {
                return git2::TreeWalkResult::Ok;
            };
            let bytes = blob.content();
            if bytes.contains(&0) {
                return git2::TreeWalkResult::Ok;
            }
            let Ok(text) = std::str::from_utf8(bytes) else {
                return git2::TreeWalkResult::Ok;
            };
            if name == "book.toml" {
                book_srcs.push((book_src_dir(&path, text), path.clone()));
            }
            if evidence {
                note_markdown_paths(&mut named, &path, text);
            }
            git2::TreeWalkResult::Ok
        })?;
        Ok(CodeRefs { named, book_srcs })
    }

    /// `path:line` of every non-markdown blob holding `needle`, sorted. A blob holds a path when
    /// it names it as written from the repository root, as a tail of a longer path, or relative to
    /// the blob's own folder (`./x.md`, `../docs/x.md`, `sub/x.md`).
    pub fn mentions(&self, needle: &str) -> Vec<String> {
        let mut found: Vec<String> = self
            .named
            .get(needle)
            .map(|hits| {
                hits.iter()
                    .map(|(path, line)| format!("{path}:{line}"))
                    .collect()
            })
            .unwrap_or_default();
        found.sort();
        found.dedup();
        found
    }

    /// D12 (1), R1: `Some(why)` when the markdown file at `rel_path` may not be renamed: it lies
    /// under a dot directory, it is a page of an mdBook, or code of `HEAD` names its path. Code
    /// that reads a path breaks when the file moves, so every reason of D-R26 blocks a rename.
    pub fn rename_block(&self, rel_path: &str) -> Option<String> {
        self.rewrite_block(rel_path)
            .or_else(|| self.code_block(rel_path))
    }

    /// D12 (1): `Some(why)` when code of `HEAD` names the path of the markdown file at
    /// `rel_path`, as `code names its path at <path>:<line>` or `code in its folder names the
    /// file at <path>:<line>`. A dot directory and an mdBook are not looked at here.
    pub fn code_block(&self, rel_path: &str) -> Option<String> {
        let normal = components(rel_path).join("/");
        let hits = self.mentions(&normal);
        let first = hits.first()?;
        let own_folder = folder_of(&normal);
        let same_folder = first
            .rsplit_once(':')
            .is_some_and(|(path, _)| folder_of(path) == own_folder);
        let more = match hits.len() {
            1 => String::new(),
            n => format!(" and {} more", n - 1),
        };
        Some(if same_folder {
            format!("code in its folder names the file at {first}{more}")
        } else {
            format!("code names its path at {first}{more}")
        })
    }

    /// D12 (1), R1: `Some(why)` when the links inside the markdown file at `rel_path` may not be
    /// rewritten: a program other than codescout parses them, as it does for a file under a dot
    /// directory and for a page of an mdBook. A path that code names blocks no rewrite: the text
    /// of the file may change, and the report lists it ([`CodeRefs::rename_block`]).
    pub fn rewrite_block(&self, rel_path: &str) -> Option<String> {
        let parts = components(rel_path);
        let normal = parts.join("/");
        if let Some(dot) = dot_directory(&parts) {
            return Some(format!(
                "it lies under the directory {dot}, whose files other tools read by name"
            ));
        }
        for (src, book_toml) in &self.book_srcs {
            if in_book_src(&normal, src) {
                return Some(format!(
                    "mdBook reads it: {book_toml} names its folder as the book source"
                ));
            }
        }
        None
    }
}

/// The mode of a symlink tree entry.
pub(crate) const LINK_MODE: i32 = 0o120000;

/// The first directory component of `parts` (a normalised path) that is a dot directory; the file
/// name is not one.
fn dot_directory(parts: &[String]) -> Option<&String> {
    parts[..parts.len().saturating_sub(1)]
        .iter()
        .find(|c| c.starts_with('.'))
}

/// Whether the normalised path `normal` lies in the book source folder `src` (empty: the whole
/// tree).
fn in_book_src(normal: &str, src: &str) -> bool {
    src.is_empty() || normal.starts_with(&format!("{src}/"))
}

/// E7a O2: whether a program other than codescout reads the markdown file at `rel_path` of the
/// checkout at `root` by its content, judged from the path and the checkout's own files: a file
/// under a dot directory (`.codescout/`, `.github/`), a root `CLAUDE.md` or `AGENTS.md`, a page of
/// an mdBook whose `book.toml` stands in a folder of the path (read from `root`, not from `HEAD`),
/// a file that an `include_str!` of a `*.rs` file of the checkout names ([`include_str_paths`]),
/// and a file that a `build.rs` watches with a `cargo:rerun-if-changed=` literal, or that lies under
/// a folder it watches ([`build_rs_paths`]).
/// The last check reads the Rust sources once per call (no `CodeRefs::load`, which walks every blob
/// of the commit), and only for a markdown path no earlier rule took.
pub(crate) fn read_by_a_program(root: &std::path::Path, rel_path: &str) -> bool {
    let parts = components(rel_path);
    if dot_directory(&parts).is_some() {
        return true;
    }
    if let [name] = parts.as_slice() {
        if name == "CLAUDE.md" || name == "AGENTS.md" {
            return true;
        }
    }
    let normal = parts.join("/");
    let door = crate::librarian::read_door::for_project(root);
    let in_book = (0..parts.len()).any(|depth| {
        let folder = parts[..depth].join("/");
        let book_toml = if folder.is_empty() {
            "book.toml".to_owned()
        } else {
            format!("{folder}/book.toml")
        };
        let path = root.join(&book_toml);
        let is_file = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
        is_file
            && door
                .text(&path)
                .is_ok_and(|text| in_book_src(&normal, &book_src_dir(&book_toml, &text)))
    });
    if in_book || !is_markdown(&normal) {
        return in_book;
    }
    let named = include_named_paths(root, &door);
    named.contains(&normal)
        || (1..parts.len()).any(|depth| named.contains(&format!("{}/", parts[..depth].join("/"))))
}

/// Paths named by Rust sources in the Git index: `include_str!` targets and `build.rs` watched
/// paths. Read the source text from the
/// checkout and cache the result per checkout, HEAD and staged Rust sources. If no Git index
/// is readable, inspect the local source tree.
fn include_named_paths(
    root: &std::path::Path,
    door: &crate::librarian::read_door::ReadDoor,
) -> std::sync::Arc<HashSet<String>> {
    type Sources = Vec<(Vec<u8>, git2::Oid)>;
    type Kept = HashMap<std::path::PathBuf, (git2::Oid, Sources, std::sync::Arc<HashSet<String>>)>;
    static KEPT: std::sync::Mutex<Option<Kept>> = std::sync::Mutex::new(None);
    let mut named = HashSet::new();
    let repo = git2::Repository::open(root).ok();
    let Some(index) = repo.as_ref().and_then(|repo| repo.index().ok()) else {
        collect_include_str_paths(root, root, door, &mut named);
        return std::sync::Arc::new(named);
    };
    let sources: Sources = index
        .iter()
        .filter(|entry| {
            matches!(entry.mode, 0o100644 | 0o100755)
                && entry.path.ends_with(b".rs")
                && !entry
                    .path
                    .rsplit(|&byte| byte == b'/')
                    .skip(1)
                    .any(|dir| dir.starts_with(b".") || dir == b"target")
        })
        .map(|entry| (entry.path, entry.id))
        .collect();
    let head = repo.as_ref().and_then(|repo| repo.head().ok()?.target());
    if let Some(head) = head {
        let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((oid, cached_sources, named)) = kept.as_ref().and_then(|k| k.get(root)) {
            if *oid == head && cached_sources == &sources {
                return named.clone();
            }
        }
    }

    for (bytes, _) in &sources {
        #[cfg(unix)]
        let rel = {
            use std::os::unix::ffi::OsStrExt;
            std::path::Path::new(std::ffi::OsStr::from_bytes(bytes))
        };
        #[cfg(not(unix))]
        let Ok(rel) = std::str::from_utf8(bytes).map(std::path::Path::new) else {
            continue;
        };
        let path = root.join(rel);
        let mut parents = path
            .ancestors()
            .skip(1)
            .take_while(|parent| *parent != root);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
            && parents.all(|parent| std::fs::symlink_metadata(parent).is_ok_and(|m| m.is_dir()))
        {
            note_named_paths(root, rel, door, &mut named);
        }
    }
    let named = std::sync::Arc::new(named);
    if let Some(head) = head {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        kept.get_or_insert_with(HashMap::new)
            .insert(root.to_path_buf(), (head, sources, named.clone()));
    }
    named
}

/// Walk source files when there is no readable Git index.
fn collect_include_str_paths(
    root: &std::path::Path,
    dir: &std::path::Path,
    door: &crate::librarian::read_door::ReadDoor,
    named: &mut HashSet<String>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if !name.starts_with('.') && name != "target" {
                collect_include_str_paths(root, &path, door, named);
            }
        } else if kind.is_file() && name.ends_with(".rs") {
            if let Ok(rel) = path.strip_prefix(root) {
                note_named_paths(root, rel, door, named);
            }
        }
    }
}

/// Add the paths that the Rust source `rel` names: its `include_str!` calls, and, for a build
/// script, its watched paths ([`build_rs_paths`]).
fn note_named_paths(
    root: &std::path::Path,
    rel: &std::path::Path,
    door: &crate::librarian::read_door::ReadDoor,
    named: &mut HashSet<String>,
) {
    let build_script = rel.file_name().is_some_and(|name| name == "build.rs");
    let Ok(text) = door.text(&root.join(rel)) else {
        return;
    };
    let has_include = text.contains(INCLUDE_STR);
    if !has_include && !build_script {
        return;
    }
    let rel = components(&rel.to_string_lossy()).join("/");
    if has_include {
        named.extend(include_str_paths(&rel, &text, &manifest_folder(root, &rel)));
    }
    if build_script {
        named.extend(build_rs_paths(&rel, &text, root));
    }
}

/// The folder of the package that holds the Rust file `rel`: the nearest folder above it, up to the
/// root, that holds a `Cargo.toml` (`CARGO_MANIFEST_DIR` of a macro in that file).
fn manifest_folder(root: &std::path::Path, rel: &str) -> String {
    let mut folder = folder_of(rel);
    loop {
        if root.join(&folder).join("Cargo.toml").is_file() || folder.is_empty() {
            return folder;
        }
        folder = folder_of(&folder);
    }
}

const INCLUDE_STR: &str = "include_str!";

/// The repository paths that the `include_str!` calls of the Rust source `text` of the file `blob`
/// name. A call is read in two forms: a string literal, relative to the folder of `blob`, and
/// `concat!(env!("CARGO_MANIFEST_DIR"), "/path")`, relative to `manifest_folder`. A macro named in
/// a `//` comment, in a string, or with any other argument (such as `OUT_DIR`) names nothing.
pub(crate) fn include_str_paths(blob: &str, text: &str, manifest_folder: &str) -> Vec<String> {
    let mut named = Vec::new();
    let mut from = 0;
    while let Some(hit) = text[from..].find(INCLUDE_STR) {
        let at = from + hit;
        from = at + INCLUDE_STR.len();
        let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);
        if text[line_start..at].contains("//") {
            continue;
        }
        let Some(open) = text[from..].trim_start().strip_prefix('(') else {
            continue;
        };
        if open.trim_start().starts_with('\\') {
            continue;
        }
        let Some(close) = matching_paren(open) else {
            break;
        };
        let arg = open[..close].trim();
        let path = if let Some(lit) = string_literal(arg) {
            resolve_in(&folder_of(blob), lit)
        } else if let Some(rel) = manifest_dir_concat(arg) {
            resolve_in(manifest_folder, rel)
        } else {
            None
        };
        named.extend(path);
        from = text.len() - open.len() + close + 1;
    }
    named
}

/// The prefixes under which a build script tells Cargo which paths it reads
/// (`println!("cargo:rerun-if-changed=PATH")`).
const RERUN_PREFIXES: [&str; 2] = ["cargo:rerun-if-changed=", "cargo::rerun-if-changed="];

/// The repository paths that a build script `text` of the file `blob` watches: a string literal
/// that starts with `cargo:rerun-if-changed=` or `cargo::rerun-if-changed=`, read from the folder
/// of `blob` after the prefix, that names an existing file or folder of the checkout at `root`. A
/// folder ends with `/`. A plain literal names nothing (a scope list such as `"src"` is not a
/// read), and neither does a literal in a `//` comment, one that names nothing, one that is
/// absolute or climbs out of the checkout, or one that names the whole checkout. A build script
/// reads what it watches, so a file there is read by a program.
pub(crate) fn build_rs_paths(blob: &str, text: &str, root: &std::path::Path) -> Vec<String> {
    let folder = folder_of(blob);
    let mut named = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '/' if text[at..].starts_with("//") => {
                while chars.next_if(|&(_, c)| c != '\n').is_some() {}
            }
            '"' => {
                let mut end = None;
                let mut escaped = false;
                for (i, c) in chars.by_ref() {
                    match (escaped, c) {
                        (true, _) => escaped = false,
                        (false, '\\') => escaped = true,
                        (false, '"') => {
                            end = Some(i);
                            break;
                        }
                        _ => {}
                    }
                }
                let Some(end) = end else { break };
                let literal = &text[at + 1..end];
                let Some(lit) = RERUN_PREFIXES
                    .iter()
                    .find_map(|p| literal.strip_prefix(p))
                    .filter(|lit| !lit.starts_with('/'))
                else {
                    continue;
                };
                let Some(rel) = resolve_in(&folder, lit).filter(|rel| !rel.is_empty()) else {
                    continue;
                };
                match std::fs::symlink_metadata(root.join(&rel)) {
                    Ok(m) if m.is_dir() => named.push(format!("{rel}/")),
                    Ok(m) if m.is_file() => named.push(rel),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    named
}

/// Byte offset of the `)` that closes an already opened paren in `s`, skipping string literals.
fn matching_paren(s: &str) -> Option<usize> {
    let (mut depth, mut in_str, mut escaped) = (1usize, false, false);
    for (i, c) in s.char_indices() {
        if in_str {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The contents of `s` when it is exactly one string literal (a trailing comma is allowed).
fn string_literal(s: &str) -> Option<&str> {
    let inner = s.strip_prefix('"')?;
    let end = inner.find('"')?;
    let rest = inner[end + 1..].trim();
    (rest.is_empty() || rest == ",").then_some(&inner[..end])
}

/// The path of `concat!(env!("CARGO_MANIFEST_DIR"), "/path")`, and only that shape.
fn manifest_dir_concat(arg: &str) -> Option<&str> {
    let body = arg.strip_prefix("concat!")?.trim_start();
    let body = body.strip_prefix('(')?.strip_suffix(')')?.trim();
    let body = body.strip_prefix("env!")?.trim_start();
    let body = body.strip_prefix('(')?.trim_start();
    let body = body.strip_prefix("\"CARGO_MANIFEST_DIR\"")?.trim_start();
    let body = body.strip_prefix(')')?.trim_start();
    let body = body.strip_prefix(',')?.trim_start();
    let path = string_literal(body)?;
    path.starts_with('/').then_some(path)
}

fn is_markdown(path: &str) -> bool {
    path.len() >= 3 && path.as_bytes()[path.len() - 3..].eq_ignore_ascii_case(b".md")
}

/// The extensions (ASCII case ignored) of blobs that hold data or logs: eval manifests, evidence
/// records, lists and tables name documents as values, and no program reads the document at the
/// path they hold.
pub(crate) const DATA_EXTENSIONS: [&str; 5] = ["jsonl", "txt", "json", "csv", "log"];

/// The audit trail of the catalog: tracked records of past calls, each naming the document a call
/// touched.
pub(crate) const AUDIT_DIR: &str = ".codescout/audit/";

/// Whether the blob at `path` counts as code for D-R26: a source or configuration file (`.rs`,
/// `.py`, `.sh`, `.toml`, `.yaml` and every other extension), which a program reads or runs, so a
/// path it names may be opened at run time. A data or log file ([`DATA_EXTENSIONS`]), a record of
/// the audit trail ([`AUDIT_DIR`]), a sidecar under `SIDECAR_DIR` (its `owner` names the document it
/// describes) and a blob under a subtree the key space excludes are not code:
/// each names documents as data, and on this repository they named most of `docs/` (I1).
fn is_code_evidence(path: &str, space: &KeySpace) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let data = name
        .rsplit_once('.')
        .is_some_and(|(_, ext)| DATA_EXTENSIONS.iter().any(|d| ext.eq_ignore_ascii_case(d)));
    let sidecar = path
        .strip_prefix(crate::librarian::augmentation_sidecar::SIDECAR_DIR)
        .is_some_and(|rest| rest.starts_with('/'));
    !data && !sidecar && !path.starts_with(AUDIT_DIR) && !space.is_outside(path)
}

/// The normalised source directory of the book that `book_toml` (a path) configures: `[book]
/// src`, default `src`, under the folder of the file. A file that is not TOML gives the default.
fn book_src_dir(book_toml: &str, text: &str) -> String {
    let src = text
        .parse::<toml::Table>()
        .ok()
        .and_then(|table| table.get("book")?.get("src")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| "src".to_owned());
    components(&format!("{}/{src}", folder_of(book_toml))).join("/")
}

/// A byte that can be part of a path written in code. Bytes of a multi-byte character count, so
/// a run never starts or ends inside one.
fn is_path_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/' | b'+' | b'@') || b >= 0x80
}

/// Index every run of path bytes in `text` that ends in `.md`, under each path it can name.
fn note_markdown_paths(named: &mut HashMap<String, Vec<(String, u32)>>, blob: &str, text: &str) {
    let bytes = text.as_bytes();
    let newlines: Vec<usize> = text.match_indices('\n').map(|(i, _)| i).collect();
    let folder = folder_of(blob);
    for (dot, _) in text.match_indices('.') {
        if !bytes
            .get(dot + 1..dot + 3)
            .is_some_and(|ext| ext.eq_ignore_ascii_case(b"md"))
        {
            continue;
        }
        // A run ends at `.md` when no path byte follows; one trailing full stop is a sentence's.
        let ends = match bytes.get(dot + 3).copied() {
            Some(b'.') => bytes.get(dot + 4).is_none_or(|&n| !is_path_byte(n)),
            Some(b) => !is_path_byte(b),
            None => true,
        };
        if !ends {
            continue;
        }
        let mut start = dot;
        while start > 0 && is_path_byte(bytes[start - 1]) {
            start -= 1;
        }
        if start == dot {
            continue;
        }
        let line = newlines.partition_point(|&n| n < start) as u32 + 1;
        for key in names_of(&folder, &text[start..dot + 3]) {
            named.entry(key).or_default().push((blob.to_owned(), line));
        }
    }
}

/// The repository paths that the text of the markdown file `blob` names (a link, or a path written
/// out), each with the lines that name it, in the sense of [`CodeRefs::mentions`]. The tracker
/// migration's inventory (`tracker_migration::inventory`, which `codescout trackers` runs) asks it
/// which lines of a document name a source being moved, and whether a line names one outside its
/// inline code spans.
pub(crate) fn paths_named_in(blob: &str, text: &str) -> HashMap<String, Vec<(String, u32)>> {
    let mut named = HashMap::new();
    note_markdown_paths(&mut named, blob, text);
    named
}

/// The repository paths a written `run` can name: each tail of it that starts at a component
/// (code may write `../docs/x.md` or `$ROOT/docs/x.md`), and the run resolved against the folder
/// of the blob that holds it.
fn names_of(blob_folder: &str, run: &str) -> HashSet<String> {
    let parts: Vec<&str> = run
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let mut names: HashSet<String> = (0..parts.len())
        .filter(|&k| parts[k] != "..")
        .map(|k| parts[k..].join("/"))
        .collect();
    names.extend(resolve_in(blob_folder, run));
    names
}

/// The repository path that the written `run` names when it is read from the folder `from`
/// (`..` climbs, `.` stays), or `None` when it climbs out of the repository.
fn resolve_in(from: &str, run: &str) -> Option<String> {
    let mut stack: Vec<&str> = from.split('/').filter(|p| !p.is_empty()).collect();
    for part in run.split('/').filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." {
            stack.pop()?;
        } else {
            stack.push(part);
        }
    }
    Some(stack.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::scan::open_commit;
    use crate::librarian::derived::testkit::{repo_with, FILE};

    fn refs_of(files: &[(&str, &[u8])]) -> CodeRefs {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let entries: Vec<(&str, u32, &[u8])> = files.iter().map(|&(p, b)| (p, FILE, b)).collect();
        let repo = repo_with(&root, &entries);
        let commit = open_commit(&repo, "HEAD").unwrap();
        let space =
            crate::librarian::derived::build::key_space_from_commit(&repo, &commit).unwrap();
        CodeRefs::load(&repo, &commit, &space).unwrap()
    }

    #[test]
    fn a_path_in_any_code_file_freezes_the_file() {
        let refs = refs_of(&[
            (
                "src/server.rs",
                b"fn a() {}\n\nconst P: &str = \"../docs/X_Y.md\";\n",
            ),
            ("docs/X_Y.md", b"# X\n"),
            ("docs/other.md", b"# O\n"),
        ]);
        let why = refs
            .rename_block("docs/X_Y.md")
            .expect("code names the path");
        assert!(why.contains("src/server.rs:3"), "{why}");
        assert_eq!(refs.mentions("docs/X_Y.md"), ["src/server.rs:3"]);
        assert_eq!(refs.rename_block("docs/other.md"), None);
    }

    #[test]
    fn a_file_name_in_code_of_the_same_folder_freezes_the_file() {
        let refs = refs_of(&[
            ("src/a/render_prompt.md", b"# P\n"),
            (
                "src/a/mod.rs",
                b"const P: &str = include_str!(\"./render_prompt.md\");\n",
            ),
        ]);
        let why = refs
            .rename_block("src/a/render_prompt.md")
            .expect("the code of its folder names it");
        assert!(why.contains("src/a/mod.rs:1"), "{why}");
    }

    #[test]
    fn a_file_name_in_code_of_another_folder_does_not_freeze() {
        let refs = refs_of(&[
            ("src/a/render_prompt.md", b"# P\n"),
            ("src/b/mod.rs", b"const P: &str = \"render_prompt.md\";\n"),
        ]);
        assert_eq!(refs.rename_block("src/a/render_prompt.md"), None);
    }

    #[test]
    fn a_relative_path_in_code_of_a_parent_folder_freezes_the_file() {
        let refs = refs_of(&[
            ("src/a/prompts/p.md", b"# P\n"),
            (
                "src/a/mod.rs",
                b"const P: &str = include_str!(\"prompts/p.md\");\n",
            ),
        ]);
        assert!(refs.rename_block("src/a/prompts/p.md").is_some());
    }

    #[test]
    fn a_dot_directory_file_is_frozen() {
        let refs = refs_of(&[(".github/ISSUE_TEMPLATE/bug_report.md", b"# Bug\n")]);
        let why = refs
            .rename_block(".github/ISSUE_TEMPLATE/bug_report.md")
            .expect("a dot directory dictates its names");
        assert!(why.contains(".github"), "{why}");
        assert_eq!(refs.rename_block("docs/github/x.md"), None);
    }

    #[test]
    fn an_mdbook_page_is_frozen() {
        let refs = refs_of(&[
            (
                "docs/manual/book.toml",
                b"[book]\ntitle = \"M\"\nsrc = \"src\"\n",
            ),
            ("docs/manual/src/SUMMARY.md", b"# S\n"),
            ("docs/manual/src/a/page.md", b"# P\n"),
            ("docs/manual/notes.md", b"# N\n"),
        ]);
        assert!(refs.rename_block("docs/manual/src/SUMMARY.md").is_some());
        assert!(refs.rename_block("docs/manual/src/a/page.md").is_some());
        assert_eq!(refs.rename_block("docs/manual/notes.md"), None);

        // No `src` key: mdBook's default is `src`.
        let refs = refs_of(&[
            ("book/book.toml", b"[book]\ntitle = \"M\"\n"),
            ("book/src/x.md", b"# X\n"),
        ]);
        assert!(refs.rename_block("book/src/x.md").is_some());

        // Another `src` names another tree.
        let refs = refs_of(&[
            ("book.toml", b"[book]\nsrc = \"pages\"\n"),
            ("pages/x.md", b"# X\n"),
            ("src/y.md", b"# Y\n"),
        ]);
        assert!(refs.rename_block("pages/x.md").is_some());
        assert_eq!(refs.rename_block("src/y.md"), None);
    }

    #[test]
    fn binary_and_markdown_blobs_are_not_read_as_code() {
        let refs = refs_of(&[
            ("docs/a.md", b"see docs/x.md\n"),
            ("blob.dat", b"docs/y.md\0\x01\x02"),
            ("latin.txt", b"docs/z.md \xff\xfe\n"),
            ("docs/x.md", b"# X\n"),
            ("docs/y.md", b"# Y\n"),
            ("docs/z.md", b"# Z\n"),
        ]);
        assert_eq!(
            refs.rename_block("docs/x.md"),
            None,
            "a markdown blob is no code"
        );
        assert_eq!(
            refs.rename_block("docs/y.md"),
            None,
            "a NUL byte marks a binary"
        );
        assert_eq!(
            refs.rename_block("docs/z.md"),
            None,
            "invalid UTF-8 is no text"
        );
    }

    /// I1: data, logs and the audit trail name documents without reading them by path. Only
    /// source files are evidence, so none of these freezes `docs/a.md`.
    #[test]
    fn data_logs_and_the_audit_trail_do_not_freeze_a_file() {
        for blob in [
            "evals/seed-manifest.jsonl",
            "evidence/run.json",
            "notes/list.txt",
            "evals/table.csv",
            "logs/run.log",
            ".codescout/audit/ripper-202611.yaml",
            "docs/augmentations/docs-a.yaml",
            "contrib/tool.rs",
        ] {
            let refs = refs_of(&[
                (".codescout/key-space.toml", b"exclude = [\"contrib\"]\n"),
                (blob, b"{\"path\": \"docs/a.md\"}\n"),
                ("docs/a.md", b"# A\n"),
            ]);
            assert_eq!(
                refs.rename_block("docs/a.md"),
                None,
                "{blob} is no code evidence"
            );
            assert!(refs.mentions("docs/a.md").is_empty(), "{blob}");
        }
    }

    #[test]
    fn a_source_file_still_freezes_a_file_it_names() {
        for blob in ["src/x.rs", "scripts/run.py", "tools/check.sh", "Cargo.toml"] {
            let refs = refs_of(&[
                (".codescout/key-space.toml", b"exclude = [\"contrib\"]\n"),
                (blob, b"P = \"docs/a.md\"\n"),
                ("docs/a.md", b"# A\n"),
            ]);
            let why = refs
                .rename_block("docs/a.md")
                .unwrap_or_else(|| panic!("{blob}"));
            assert!(why.contains(&format!("{blob}:1")), "{why}");
        }
        // The extension is read without case, so `RUN.JSONL` is data as well.
        let refs = refs_of(&[("RUN.JSONL", b"docs/a.md\n"), ("docs/a.md", b"# A\n")]);
        assert_eq!(refs.rename_block("docs/a.md"), None);
    }

    /// D12 (1): code that names a path blocks a rename of the file, never an edit of its text.
    #[test]
    fn a_path_named_by_code_blocks_the_rename_but_not_the_rewrite() {
        let refs = refs_of(&[
            ("src/server.rs", b"const P: &str = \"../docs/X_Y.md\";\n"),
            ("docs/X_Y.md", b"# X\n"),
        ]);
        assert_eq!(refs.rewrite_block("docs/X_Y.md"), None);
        let why = refs
            .rename_block("docs/X_Y.md")
            .expect("code names the path");
        assert!(why.contains("src/server.rs:1"), "{why}");
    }

    /// The two cases where a reader other than codescout parses the links of the file stay blocked
    /// for a rewrite, with the reason texts the rename block gives.
    #[test]
    fn a_dot_directory_and_an_mdbook_page_block_the_rewrite() {
        let refs = refs_of(&[
            (".github/ISSUE_TEMPLATE/bug_report.md", b"# Bug\n"),
            ("docs/manual/book.toml", b"[book]\nsrc = \"src\"\n"),
            ("docs/manual/src/a.md", b"# A\n"),
        ]);
        let dot = ".github/ISSUE_TEMPLATE/bug_report.md";
        let why = refs.rewrite_block(dot).expect("a dot directory");
        assert!(why.contains(".github"), "{why}");
        assert_eq!(refs.rewrite_block(dot), refs.rename_block(dot));
        let book = "docs/manual/src/a.md";
        let why = refs.rewrite_block(book).expect("an mdBook page");
        assert!(why.contains("mdBook reads it"), "{why}");
        assert_eq!(refs.rewrite_block(book), refs.rename_block(book));
    }

    /// E7a O2: the live writer's rule reads the path and the checkout's `book.toml` files.
    #[test]
    fn the_live_path_rule_reads_dot_directories_root_instruction_files_and_book_sources() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("book")).unwrap();
        std::fs::write(root.join("book/book.toml"), "[book]\nsrc = \"pages\"\n").unwrap();
        std::fs::write(root.join("book.toml"), "[book]\n").unwrap();
        for (rel, read) in [
            (".codescout/system-prompt.md", true),
            (".github/ISSUE_TEMPLATE/bug.md", true),
            ("CLAUDE.md", true),
            ("AGENTS.md", true),
            ("./CLAUDE.md", true),
            ("src/page.md", true),
            ("book/pages/a/b.md", true),
            ("book/src/a.md", false),
            ("docs/CLAUDE.md", false),
            ("docs/github/x.md", false),
            ("docs/x.md", false),
        ] {
            assert_eq!(read_by_a_program(root, rel), read, "{rel}");
        }
    }

    /// E7a O2: a file that an `include_str!` of a Rust source file names is read by a program, by
    /// the literal as written (relative to the source file) or by `CARGO_MANIFEST_DIR`; a path
    /// that a comment or a string names is not.
    #[test]
    fn the_live_path_rule_reads_the_files_an_include_str_names() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        // The calls are built at run time: tests/packaged_includes.rs scans this file for the macro
        // text, and a fixture holding it would be read as a call of this crate.
        let call = |arg: &str| format!("include_str{}({arg})", '!');
        let manifest = |path: &str| {
            call(&format!(
                "concat!(env!(\"CARGO_MANIFEST_DIR\"), \"{path}\")"
            ))
        };
        write("Cargo.toml", "[package]\nname = \"x\"\n");
        write(
            "src/prompts/mod.rs",
            &format!(
                "const G: &str = {};\nconst H: &str = {};\n// {} is no call; see docs/prose.md\nconst S: &str = \"docs/string.md\";\n",
                call("\"guides/a.md\""),
                call("\n    \"../../docs/h.md\",\n"),
                call("\"guides/comment.md\""),
            ),
        );
        write(
            "src/tools/t.rs",
            &format!(
                "const M: &str = {};\nconst O: &str = {};\n",
                manifest("/docs/m.md"),
                call("concat!(env!(\"OUT_DIR\"), \"/out.md\")"),
            ),
        );
        write("crates/e/Cargo.toml", "[package]\nname = \"e\"\n");
        write(
            "crates/e/src/lib.rs",
            &format!("const M: &str = {};\n", manifest("/README.md")),
        );
        write(
            "target/x.rs",
            &format!("const T: &str = {};\n", call("\"t.md\"")),
        );
        for (rel, read) in [
            ("src/prompts/guides/a.md", true),
            ("docs/h.md", true), // `..` segments resolve
            ("docs/m.md", true), // from the package root
            ("crates/e/README.md", true),
            ("src/prompts/guides/comment.md", false),
            ("docs/prose.md", false),
            ("docs/string.md", false),
            ("out.md", false),
            ("target/t.md", false), // a build directory holds no source
            ("src/prompts/guides/b.md", false),
        ] {
            assert_eq!(read_by_a_program(root, rel), read, "{rel}");
        }
    }

    /// A folder that a `build.rs` watches with a `cargo:rerun-if-changed=` literal makes every markdown
    /// file under it read by a program; a file elsewhere is not.
    #[test]
    fn a_folder_a_build_script_names_holds_files_read_by_a_program() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "build.rs",
            "fn main() {\n    println!(\"cargo:rerun-if-changed=docs/x/files\");\n}\n",
        );
        write("docs/x/files/k/a.md", "# a\n");
        write("docs/x/other.md", "# other\n");
        for (rel, read) in [("docs/x/files/k/a.md", true), ("docs/x/other.md", false)] {
            assert_eq!(read_by_a_program(root, rel), read, "{rel}");
        }
    }

    /// A literal that the rule would accept but for one refusal counts for nothing: one in a `//`
    /// comment, an absolute one, one that names nothing or the whole checkout, a plain one (a folder
    /// or a file), and one of a file that is not named `build.rs`.
    #[test]
    fn a_literal_in_a_comment_or_naming_nothing_counts_for_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "build.rs",
            "// println!(\"cargo:rerun-if-changed=docs/y\");\nfn main() {\n    println!(\"cargo:rerun-if-changed=/docs/other.md\");\n    println!(\"cargo:rerun-if-changed=docs/missing\");\n    println!(\"cargo:rerun-if-changed=.\");\n    println!(\"cargo:rerun-if-changed=\");\n}\nconst FOLDER: &str = \"docs/t\";\nconst FILE: &str = \"docs/plain.md\";\n",
        );
        write(
            "tools.rs",
            "fn main() {\n    println!(\"cargo:rerun-if-changed=docs/z\");\n}\n",
        );
        write("docs/y/b.md", "# b\n");
        write("docs/t/c.md", "# c\n");
        write("docs/z/d.md", "# d\n");
        write("docs/other.md", "# other\n");
        write("docs/plain.md", "# plain\n");
        for rel in [
            "docs/y/b.md",
            "docs/t/c.md",
            "docs/z/d.md",
            "docs/other.md",
            "docs/plain.md",
        ] {
            assert!(!read_by_a_program(root, rel), "{rel}");
        }
    }

    /// A relative literal is read from the folder of its `build.rs` and may climb to a file of the
    /// checkout, but never out of it.
    #[test]
    fn a_literal_may_climb_within_the_checkout_but_not_out_of_it() {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("repo");
        let write = |path: std::path::PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            root.join("crates/e/build.rs"),
            "fn main() {\n    println!(\"cargo:rerun-if-changed=../../docs/other.md\");\n    println!(\"cargo:rerun-if-changed=../../../x.md\");\n}\n",
        );
        write(root.join("docs/other.md"), "# other\n");
        // Joined naively, `../../../x.md` from `crates/e` lands on this file, outside the checkout.
        write(outer.path().join("x.md"), "# outside\n");
        assert!(read_by_a_program(&root, "docs/other.md"));
        let text = std::fs::read_to_string(root.join("crates/e/build.rs")).unwrap();
        assert_eq!(
            build_rs_paths("crates/e/build.rs", &text, &root),
            ["docs/other.md"]
        );
    }

    /// Both `cargo:rerun-if-changed=` and `cargo::rerun-if-changed=` watch a path, read from the folder
    /// of its `build.rs`, and a file (not only a folder) can be watched.
    #[test]
    fn a_rerun_if_changed_literal_names_a_path_from_the_folder_of_its_build_script() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "build.rs",
            "fn main() {\n    println!(\"cargo:rerun-if-changed=src/prompts/guides\");\n    println!(\"cargo::rerun-if-changed=docs/single.md\");\n}\n",
        );
        write(
            "crates/e/build.rs",
            "fn main() {\n    println!(\"cargo:rerun-if-changed=text\");\n}\n",
        );
        write("src/prompts/guides/g.md", "# g\n");
        write("src/prompts/guides/sub/h.md", "# h\n");
        write("src/prompts/loose.md", "# loose\n");
        write("docs/single.md", "# single\n");
        write("docs/single.md.bak.md", "# no\n");
        write("crates/e/text/t.md", "# t\n");
        write("text/u.md", "# u\n");
        for (rel, read) in [
            ("src/prompts/guides/g.md", true),
            ("src/prompts/guides/sub/h.md", true),
            ("src/prompts/loose.md", false),
            ("docs/single.md", true),
            ("docs/single.md.bak.md", false),
            ("crates/e/text/t.md", true),
            ("text/u.md", false), // read from the folder of the build script, not the root
        ] {
            assert_eq!(read_by_a_program(root, rel), read, "{rel}");
        }
    }

    /// A committed checkout (the walk over the Git index) reads a watched `build.rs` path too, one
    /// that holds no `include_str!`.
    #[test]
    fn a_committed_build_script_names_files_read_by_a_program() {
        use crate::librarian::derived::testkit::committed_checkout;

        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        committed_checkout(
            &root,
            &[
                (
                    "build.rs",
                    "fn main() {\n    println!(\"cargo:rerun-if-changed=docs/x/files\");\n}\n",
                ),
                ("docs/x/files/k/a.md", "# a\n"),
                ("docs/x/other.md", "# other\n"),
            ],
        );
        assert!(read_by_a_program(&root, "docs/x/files/k/a.md"));
        assert!(!read_by_a_program(&root, "docs/x/other.md"));
    }

    /// `build_rs_paths` ends a folder with `/` and a file without, and drops what does not exist.
    #[test]
    fn build_rs_paths_names_folders_with_a_slash_and_files_without() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs/x/files")).unwrap();
        std::fs::write(root.join("docs/x/one.md"), "# one\n").unwrap();
        let text = "println!(\"cargo:rerun-if-changed=docs/x/files\");\nprintln!(\"cargo::rerun-if-changed=docs/x/one.md\");\nprintln!(\"cargo:rerun-if-changed=docs/nope\");\n";
        let mut named = build_rs_paths("build.rs", text, root);
        named.sort();
        assert_eq!(named, ["docs/x/files/", "docs/x/one.md"]);
    }

    /// Only a watched path is a build input: a plain literal names nothing, a folder (a scope list
    /// such as `DIRTY_SCOPE`) or a file (git-status scope, not read content).
    #[test]
    fn only_a_watched_path_of_a_build_script_is_a_build_input() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "build.rs",
            "const SCOPE: &[&str] = &[\"src\"];\nconst FILE: &str = \"docs/plain.md\";\nfn main() {\n    println!(\"cargo:rerun-if-changed=docs/x/files\");\n}\n",
        );
        write("src/a.md", "# a\n");
        write("docs/plain.md", "# plain\n");
        write("docs/x/files/k/a.md", "# a\n");
        for (rel, read) in [
            ("docs/x/files/k/a.md", true),
            ("docs/plain.md", false),
            ("src/a.md", false),
        ] {
            assert_eq!(read_by_a_program(root, rel), read, "{rel}");
        }
    }

    /// The real `build.rs` names the box text folder by a watched literal the rule reads: the text
    /// files under it are read by a program, and nothing else is made so by its scope list or its
    /// fallback. Without the `files` folder the fallback parent is not a literal, so the entries
    /// and the readme beside it (which `event_create` must still accept events on) stay unread.
    #[test]
    fn the_real_build_script_names_the_box_text_folder() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let build = std::fs::read_to_string(manifest.join("build.rs")).unwrap();
        let composition = "docs/boxes/context-engineering/composition";
        let checkout = |files: bool| {
            let dir = tempfile::tempdir().unwrap();
            let write = |rel: &str, text: &str| {
                let path = dir.path().join(rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            };
            write("build.rs", &build);
            write(&format!("{composition}/readme.md"), "# readme\n");
            write("src/prompts/README.md", "# readme\n");
            if files {
                write(&format!("{composition}/files/k/a.md"), "# a\n");
            }
            dir
        };

        let with_files = checkout(true);
        let root = with_files.path();
        assert!(read_by_a_program(
            root,
            &format!("{composition}/files/k/a.md")
        ));
        assert!(!read_by_a_program(
            root,
            &format!("{composition}/readme.md")
        ));
        assert!(!read_by_a_program(root, "src/prompts/README.md"));

        let without_files = checkout(false);
        let root = without_files.path();
        assert!(!read_by_a_program(
            root,
            &format!("{composition}/readme.md")
        ));
        assert!(!read_by_a_program(root, "src/prompts/README.md"));
    }

    #[test]
    fn the_live_include_scan_tracks_index_changes_without_a_new_commit() {
        use crate::librarian::derived::testkit::committed_checkout;

        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        committed_checkout(&root, &[("note.md", "# Note\n")]);
        let source = root.join("local.rs");
        let body = format!("const TEXT: &str = include_str{}(\"note.md\");\n", '!');

        std::fs::write(&source, &body).unwrap();
        assert!(!read_by_a_program(&root, "note.md"));

        std::fs::write(&source, "const TEXT: &str = \"\";\n").unwrap();
        let repo = git2::Repository::open(&root).unwrap();
        let mut index = repo.index().unwrap();
        let rel = std::path::Path::new("local.rs");
        index.add_path(rel).unwrap();
        index.write().unwrap();
        std::fs::write(&source, body).unwrap();
        assert!(read_by_a_program(&root, "note.md"));

        index.remove_path(rel).unwrap();
        index.write().unwrap();
        assert!(source.is_file());
        assert!(!read_by_a_program(&root, "note.md"));
    }
}
