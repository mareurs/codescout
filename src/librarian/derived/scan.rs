//! Scan one commit's tree for markdown blobs, through `git2` only.
//!
//! Nothing here touches the working tree: the derived index describes a commit, so a dirty
//! checkout cannot change it. Every blob is read from the object database.

use std::collections::BTreeSet;

use anyhow::Context;
use sha2::{Digest, Sha256};

use crate::librarian::identity::key_space::KeySpace;
use crate::librarian::lifecycle::layout::is_box_support_path;

/// Why a markdown blob has no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// The bytes are not valid UTF-8.
    NotUtf8,
    /// The tree entry is a symlink (mode 120000).
    Symlink,
    /// The key space excludes the path.
    OutsideKeySpace,
    /// The working-tree file is on disk but the read door refused it (a directory at a tracked
    /// `x.md` path, a file outside the repository, a deny-listed one). Only a working-tree read
    /// makes it; a commit scan never does (E4b1-R11).
    ReadRefused,
}

impl Skip {
    /// The stable reason string recorded for a skipped file.
    pub fn reason(&self) -> &'static str {
        match self {
            Skip::NotUtf8 => "not_utf8",
            Skip::Symlink => "symlink",
            Skip::OutsideKeySpace => "outside_key_space",
            Skip::ReadRefused => "read_refused",
        }
    }
}

/// One `.md` blob of a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedFile {
    /// Git-root-relative, `/`-separated.
    pub rel_path: String,
    /// Lower-case hex SHA-256 of the raw blob bytes. Computed for every listed blob, skipped
    /// ones included, so a blob missing from the local object database (a partial clone, for
    /// example) aborts the scan.
    pub sha256: String,
    /// The text, or why there is none.
    pub text: Result<String, Skip>,
}

/// Resolve `rev` (`HEAD` or a sha) to a commit.
pub fn open_commit<'r>(repo: &'r git2::Repository, rev: &str) -> anyhow::Result<git2::Commit<'r>> {
    repo.revparse_single(rev)
        .and_then(|obj| obj.peel_to_commit())
        .with_context(|| format!("resolving {rev:?} to a commit"))
}

/// What `rel_path` holds in a commit's tree, as [`entry_at`] types it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EntryAt {
    /// The tree has no entry at the path, or the path runs through a file, a submodule or a
    /// symlinked directory (git has no entry below those).
    Absent,
    /// The entry is a symlink (mode 120000).
    Symlink,
    /// The entry is no blob: a directory or a submodule.
    NotBlob,
    /// The entry is a blob whose bytes are not valid UTF-8.
    NotUtf8,
    /// A regular-file blob and its text.
    Text(String),
}

/// What `rel_path` holds in `commit`'s tree: the typed form of [`blob_text`]'s read. Empty path
/// components are dropped, as [`blob_text`] drops them. An error only when git cannot read an
/// object (a blob missing from the object database, for example).
pub(super) fn entry_at(
    repo: &git2::Repository,
    commit: &git2::Commit,
    rel_path: &str,
) -> anyhow::Result<EntryAt> {
    Ok(match find_entry(repo, commit, rel_path)? {
        Found::At(entry) => entry,
        Found::UnderLink(_) => EntryAt::Absent,
    })
}

/// What [`find_entry`] found: the typed entry, or the symlinked directory the path runs through
/// (the whole path up to and including that link). [`entry_at`] reads the second as absent, which
/// is what git holds below a link; [`blob_text`] refuses it, loudly.
enum Found {
    At(EntryAt),
    UnderLink(String),
}

/// The one walk down `commit`'s tree to `rel_path` that [`entry_at`] and [`blob_text`] share.
fn find_entry(
    repo: &git2::Repository,
    commit: &git2::Commit,
    rel_path: &str,
) -> anyhow::Result<Found> {
    let parts: Vec<&str> = rel_path.split('/').filter(|p| !p.is_empty()).collect();
    let Some((leaf, dirs)) = parts.split_last() else {
        return Ok(Found::At(EntryAt::Absent));
    };
    let mut tree = commit.tree()?;
    for (i, part) in dirs.iter().enumerate() {
        let next = {
            let Some(entry) = tree.get_name(part) else {
                return Ok(Found::At(EntryAt::Absent));
            };
            if entry.filemode() == SYMLINK_MODE {
                return Ok(Found::UnderLink(parts[..=i].join("/")));
            }
            if entry.kind() != Some(git2::ObjectType::Tree) {
                return Ok(Found::At(EntryAt::Absent));
            }
            repo.find_tree(entry.id()).with_context(|| {
                format!("reading tree {} in {}", parts[..=i].join("/"), commit.id())
            })?
        };
        tree = next;
    }
    let Some(entry) = tree.get_name(leaf) else {
        return Ok(Found::At(EntryAt::Absent));
    };
    // A link is a blob in git's eyes: ask for it before the kind.
    if entry.filemode() == SYMLINK_MODE {
        return Ok(Found::At(EntryAt::Symlink));
    }
    if entry.kind() != Some(git2::ObjectType::Blob) {
        return Ok(Found::At(EntryAt::NotBlob));
    }
    let blob = repo
        .find_blob(entry.id())
        .with_context(|| format!("reading {rel_path} in {}", commit.id()))?;
    Ok(Found::At(match std::str::from_utf8(blob.content()) {
        Ok(text) => EntryAt::Text(text.to_string()),
        Err(_) => EntryAt::NotUtf8,
    }))
}

/// The UTF-8 text of `rel_path` in `commit`'s tree. `None` when the path is absent; an error
/// when the blob is not UTF-8, or when the file or any directory on its path is a symlink in
/// the commit (a symlinked config must be loud, never absent and never a bogus parse).
pub fn blob_text(
    repo: &git2::Repository,
    commit: &git2::Commit,
    rel_path: &str,
) -> anyhow::Result<Option<String>> {
    let id = commit.id();
    match find_entry(repo, commit, rel_path)? {
        Found::At(EntryAt::Absent) => Ok(None),
        Found::At(EntryAt::Text(text)) => Ok(Some(text)),
        Found::At(EntryAt::Symlink) => {
            anyhow::bail!("{rel_path} in {id} is a symlink ({rel_path} is a link in the commit)")
        }
        Found::UnderLink(link) => {
            anyhow::bail!("{rel_path} in {id} lies under a symlinked directory {link}")
        }
        Found::At(EntryAt::NotBlob) => anyhow::bail!("{rel_path} in {id} is not a file"),
        Found::At(EntryAt::NotUtf8) => anyhow::bail!("{rel_path} in {id} is not UTF-8"),
    }
}

/// Every `.md` blob in `commit`'s tree (extension compared case-sensitively), sorted by path.
pub fn scan_commit(
    repo: &git2::Repository,
    commit: &git2::Commit,
    space: &KeySpace,
) -> anyhow::Result<Vec<ScannedFile>> {
    let mut files = Vec::new();
    collect(repo, &commit.tree()?, "", true, space, &mut files)?;
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(files)
}

/// The mode of a symlink tree entry.
const SYMLINK_MODE: i32 = 0o120000;

fn collect(
    repo: &git2::Repository,
    tree: &git2::Tree,
    prefix: &str,
    // False when `prefix` was spelled lossily because a directory name on it is not UTF-8.
    path_ok: bool,
    space: &KeySpace,
    out: &mut Vec<ScannedFile>,
) -> anyhow::Result<()> {
    for entry in tree.iter() {
        // A path that is not UTF-8 cannot be a `rel_path`. Its lossy spelling is kept so the
        // file is still reported, as `NotUtf8`, instead of vanishing.
        let (name, name_ok) = match std::str::from_utf8(entry.name_bytes()) {
            Ok(n) => (n.to_string(), true),
            Err(_) => (
                String::from_utf8_lossy(entry.name_bytes()).into_owned(),
                false,
            ),
        };
        let rel_path = format!("{prefix}{name}");
        if entry.kind() == Some(git2::ObjectType::Tree) {
            let sub = repo
                .find_tree(entry.id())
                .with_context(|| format!("reading tree {rel_path}"))?;
            collect(
                repo,
                &sub,
                &format!("{rel_path}/"),
                path_ok && name_ok,
                space,
                out,
            )?;
        } else if let Some(file) = scanned(repo, &entry, rel_path, path_ok && name_ok, space)? {
            out.push(file);
        }
    }
    Ok(())
}

/// What the scan lists for the tree entry `entry` that is no tree, found at `rel_path`: a `.md`
/// blob (the extension compared case-sensitively) as a [`ScannedFile`], and anything else (a
/// submodule, which is a commit entry with no blob here, another name, or an entry file of a box
/// below `files/` or `.hidden/`, which is no document) as `None`.
///
/// `path_ok` is false when `rel_path` was spelled lossily because a name on it is not UTF-8. The
/// one classification of [`scan_commit`] and [`scan_paths`].
fn scanned(
    repo: &git2::Repository,
    entry: &git2::TreeEntry,
    rel_path: String,
    path_ok: bool,
    space: &KeySpace,
) -> anyhow::Result<Option<ScannedFile>> {
    // `rel_path` ends with the entry's own name after a `/` (or is that name), so it ends with
    // `.md` exactly when the name does.
    if entry.kind() != Some(git2::ObjectType::Blob)
        || !rel_path.ends_with(".md")
        || is_box_support_path(&rel_path)
    {
        return Ok(None);
    }
    let blob = repo
        .find_blob(entry.id())
        .with_context(|| format!("reading blob {rel_path}"))?;
    let bytes = blob.content();
    let sha256 = format!("{:x}", Sha256::digest(bytes));
    // An excluded path's bytes are never decoded.
    let text = if space.is_outside(&rel_path) {
        Err(Skip::OutsideKeySpace)
    } else if entry.filemode() == SYMLINK_MODE {
        Err(Skip::Symlink)
    } else if !path_ok {
        Err(Skip::NotUtf8)
    } else {
        std::str::from_utf8(bytes)
            .map(str::to_string)
            .map_err(|_| Skip::NotUtf8)
    };
    Ok(Some(ScannedFile {
        rel_path,
        sha256,
        text,
    }))
}

/// The files [`scan_commit`] lists at `paths` of `commit`, classified as it classifies them,
/// sorted by path: a `.md` blob (a regular file, a symlink, a file outside the key space) is its
/// [`ScannedFile`]; a path the commit holds as no blob (a directory, a submodule, a path under a
/// file or a link, a missing one) is absent from the result, as it is from the scan.
///
/// Every path is valid UTF-8 without `\` or U+FFFD (the refresh plan goes full for any other), so
/// a path names one tree entry, looked up by its exact bytes.
pub(super) fn scan_paths(
    repo: &git2::Repository,
    commit: &git2::Commit,
    space: &KeySpace,
    paths: &BTreeSet<String>,
) -> anyhow::Result<Vec<ScannedFile>> {
    let root = commit.tree()?;
    let mut files = Vec::new();
    'paths: for rel_path in paths {
        let parts: Vec<&str> = rel_path.split('/').collect();
        let Some((leaf, dirs)) = parts.split_last() else {
            continue;
        };
        let mut tree = root.clone();
        for (i, part) in dirs.iter().enumerate() {
            let next = {
                // The scan descends into trees alone: a path under a file, a link or a submodule
                // is not listed.
                let Some(entry) = tree.get_name(part) else {
                    continue 'paths;
                };
                if entry.kind() != Some(git2::ObjectType::Tree) {
                    continue 'paths;
                }
                repo.find_tree(entry.id())
                    .with_context(|| format!("reading tree {}", parts[..=i].join("/")))?
            };
            tree = next;
        }
        let Some(entry) = tree.get_name(leaf) else {
            continue;
        };
        // A tree at the path is a directory: `scanned` lists blobs alone.
        if let Some(file) = scanned(repo, &entry, rel_path.clone(), true, space)? {
            files.push(file);
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::testkit::{repo_with, repo_with_raw_tree, FILE, LINK};

    fn scan(repo: &git2::Repository, space: &KeySpace) -> Vec<ScannedFile> {
        let commit = open_commit(repo, "HEAD").unwrap();
        scan_commit(repo, &commit, space).unwrap()
    }

    #[test]
    fn a_scripts_folder_markdown_is_no_document_and_takes_no_key() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("docs/boxes/scripts/notes.md", FILE, b"x"),
                ("docs/boxes/b/scripts/README.md", FILE, b"x"),
                ("docs/boxes/b/c/scripts/readme.md", FILE, b"x"),
                ("docs/boxes/b/c/2026-11-27-a.md", FILE, b"x"),
            ],
        );
        let files = scan(&repo, &KeySpace::empty());
        let paths: Vec<&str> = files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(paths, ["docs/boxes/b/c/2026-11-27-a.md"]);
    }

    #[test]
    fn lists_only_md_blobs_sorted_by_path() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("z.md", FILE, b"z"),
                ("docs/b.md", FILE, b"b"),
                ("docs/a.md", FILE, b"a"),
                ("src/main.rs", FILE, b"fn main() {}"),
                ("README.txt", FILE, b"txt"),
                ("a.md", FILE, b"root a"),
            ],
        );
        let files = scan(&repo, &KeySpace::empty());
        let paths: Vec<&str> = files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(paths, ["a.md", "docs/a.md", "docs/b.md", "z.md"]);
        assert_eq!(files[1].text, Ok("a".to_string()));
    }

    /// Git lists a tree by raw bytes; `rel_path` is the lossy spelling. Here the two orders
    /// differ, so the sort in `scan_commit` is what puts the list in path order: `\xfe` reads
    /// U+FFFD (EF BF BD), which sorts before U+FFFF (EF BF BF), while in the tree the byte FE
    /// sorts after EF. (For any valid UTF-8 names git's order is already the path order, which
    /// is why `lists_only_md_blobs_sorted_by_path` cannot tell a sort from no sort.)
    #[test]
    fn the_list_is_in_path_order_where_git_lists_the_names_in_another_order() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with_raw_tree(dir.path(), |repo, root| {
            let blob = repo.blob(b"x").unwrap();
            root.insert(&b"\xfe.md"[..], blob, FILE as i32).unwrap();
            root.insert("\u{ffff}.md", blob, FILE as i32).unwrap();
        });
        let commit = open_commit(&repo, "HEAD").unwrap();
        let tree = commit.tree().unwrap();
        let git_order: Vec<Vec<u8>> = tree.iter().map(|e| e.name_bytes().to_vec()).collect();
        assert_eq!(
            git_order,
            ["\u{ffff}.md".as_bytes().to_vec(), b"\xfe.md".to_vec()],
            "the premise: git's own order is not the path order"
        );
        let files = scan(&repo, &KeySpace::empty());
        let paths: Vec<&str> = files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(paths, ["\u{fffd}.md", "\u{ffff}.md"]);
    }

    #[test]
    fn a_non_utf8_file_is_skipped_with_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("bad.md", FILE, &[0x66, 0xff, 0xfe, 0x6f]),
                ("ok.md", FILE, b"fine"),
            ],
        );
        let files = scan(&repo, &KeySpace::empty());
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].rel_path, "bad.md");
        // Strict decoding: no U+FFFD substitution, the file has no text at all.
        assert_eq!(files[0].text, Err(Skip::NotUtf8));
        assert_eq!(files[0].text.as_ref().unwrap_err().reason(), "not_utf8");
        assert_eq!(files[1].text, Ok("fine".to_string()));
    }

    /// A directory a repository ships as a link is one tree entry of mode symlink, named without
    /// `.md`: the scan lists nothing for it and nothing below it, so a document of another place
    /// is never catalogued as one of this checkout.
    #[test]
    fn a_symlinked_directory_lists_nothing_below_it() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("docs/trackers", LINK, b"../outside"),
                ("docs/a.md", FILE, b"a"),
            ],
        );
        let files = scan(&repo, &KeySpace::empty());
        let paths: Vec<&str> = files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(paths, ["docs/a.md"]);
    }

    #[test]
    fn a_symlink_entry_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[("link.md", LINK, b"real.md"), ("real.md", FILE, b"body")],
        );
        let files = scan(&repo, &KeySpace::empty());
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].rel_path, "link.md");
        assert_eq!(files[0].text, Err(Skip::Symlink));
        assert_eq!(files[0].text.as_ref().unwrap_err().reason(), "symlink");
        assert_eq!(files[1].text, Ok("body".to_string()));
    }

    #[test]
    fn an_excluded_path_is_listed_but_its_text_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        // The excluded file is not UTF-8: had its text been decoded, the skip would be
        // `NotUtf8`, not `OutsideKeySpace`.
        let repo = repo_with(
            dir.path(),
            &[
                ("contrib/pi/AGENTS.md", FILE, &[0xff, 0xfe]),
                ("docs/a.md", FILE, b"a"),
            ],
        );
        let space = KeySpace::from_patterns(&["contrib"]).unwrap();
        let files = scan(&repo, &space);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].rel_path, "contrib/pi/AGENTS.md");
        assert_eq!(files[0].text, Err(Skip::OutsideKeySpace));
        assert_eq!(
            files[0].text.as_ref().unwrap_err().reason(),
            "outside_key_space"
        );
        assert_eq!(files[1].text, Ok("a".to_string()));
    }

    #[test]
    fn sha256_matches_the_old_walks_hex_form() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(dir.path(), &[("a.md", FILE, b"hello\n")]);
        let files = scan(&repo, &KeySpace::empty());
        // `printf 'hello\n' | sha256sum`: 64 lower-case hex digits over the raw bytes.
        assert_eq!(
            files[0].sha256,
            "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03"
        );
    }

    #[test]
    fn an_uppercase_md_extension_is_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("NOTES.MD", FILE, b"x"),
                ("Notes.Md", FILE, b"x"),
                ("n.md", FILE, b"x"),
            ],
        );
        let files = scan(&repo, &KeySpace::empty());
        let paths: Vec<&str> = files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(paths, ["n.md"]);
    }

    #[test]
    fn an_empty_repo_with_no_commit_is_an_error_naming_head() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let err = open_commit(&repo, "HEAD").unwrap_err();
        assert!(format!("{err:#}").contains("HEAD"), "got: {err:#}");
    }

    #[test]
    fn blob_text_returns_none_for_an_absent_path_and_an_error_for_non_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                (".codescout/repo.toml", FILE, b"id = 'x'\n"),
                ("bad.toml", FILE, &[0xff, 0xfe]),
            ],
        );
        let commit = open_commit(&repo, "HEAD").unwrap();
        assert_eq!(
            blob_text(&repo, &commit, ".codescout/repo.toml").unwrap(),
            Some("id = 'x'\n".to_string())
        );
        assert_eq!(blob_text(&repo, &commit, "absent.toml").unwrap(), None);
        let err = blob_text(&repo, &commit, "bad.toml").unwrap_err();
        assert!(format!("{err:#}").contains("bad.toml"), "got: {err:#}");
    }

    #[test]
    fn open_commit_accepts_a_sha() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(dir.path(), &[("a.md", FILE, b"a")]);
        let head = open_commit(&repo, "HEAD").unwrap().id();
        let by_sha = open_commit(&repo, &head.to_string()).unwrap();
        assert_eq!(by_sha.id(), head);
    }

    #[test]
    fn commit_ids_are_reproducible() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let ra = repo_with(a.path(), &[("a.md", FILE, b"a")]);
        let rb = repo_with(b.path(), &[("a.md", FILE, b"a")]);
        assert_eq!(
            open_commit(&ra, "HEAD").unwrap().id(),
            open_commit(&rb, "HEAD").unwrap().id()
        );
    }

    #[test]
    fn a_non_utf8_directory_name_marks_its_children_not_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with_raw_tree(dir.path(), |repo, root| {
            let blob = repo.blob(b"valid utf-8 text").unwrap();
            let mut sub = repo.treebuilder(None).unwrap();
            sub.insert("x.md", blob, FILE as i32).unwrap();
            let mut deep = repo.treebuilder(None).unwrap();
            deep.insert("y.md", blob, FILE as i32).unwrap();
            let deep_id = deep.write().unwrap();
            sub.insert("inner", deep_id, 0o040000).unwrap();
            let sub_id = sub.write().unwrap();
            // `d\xFFr/` is not UTF-8, so its children can only be named by the lossy spelling
            // `d\u{FFFD}r/x.md`. A real directory `d\u{FFFD}r` is valid UTF-8 and can exist, so
            // that spelling is not a trustworthy `rel_path`: the children are reported `NotUtf8`
            // and their bytes are never read as text (see the `skipped` key in `schema.rs`).
            root.insert(&b"d\xffr"[..], sub_id, 0o040000).unwrap();
            root.insert("a.md", blob, FILE as i32).unwrap();
        });
        let files = scan(&repo, &KeySpace::empty());
        let by_path: Vec<(&str, &Result<String, Skip>)> = files
            .iter()
            .map(|f| (f.rel_path.as_str(), &f.text))
            .collect();
        assert_eq!(
            by_path,
            [
                ("a.md", &Ok("valid utf-8 text".to_string())),
                ("d\u{fffd}r/inner/y.md", &Err(Skip::NotUtf8)),
                ("d\u{fffd}r/x.md", &Err(Skip::NotUtf8)),
            ]
        );
    }

    #[test]
    fn a_non_utf8_leaf_name_is_reported_not_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with_raw_tree(dir.path(), |repo, root| {
            let blob = repo.blob(b"valid utf-8 text").unwrap();
            root.insert(&b"b\xff.md"[..], blob, FILE as i32).unwrap();
            root.insert("ok.md", blob, FILE as i32).unwrap();
        });
        let files = scan(&repo, &KeySpace::empty());
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].rel_path, "b\u{fffd}.md");
        assert_eq!(files[0].text, Err(Skip::NotUtf8));
        assert_eq!(files[1].rel_path, "ok.md");
        assert_eq!(files[1].text, Ok("valid utf-8 text".to_string()));
    }

    #[test]
    fn blob_text_refuses_a_symlinked_leaf() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(dir.path(), &[("repo.toml", LINK, b"elsewhere.toml")]);
        let commit = open_commit(&repo, "HEAD").unwrap();
        let err = blob_text(&repo, &commit, "repo.toml").unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("repo.toml") && msg.contains("symlink"),
            "got: {msg}"
        );
        assert!(
            msg.contains(&commit.id().to_string()),
            "names the commit: {msg}"
        );
    }

    #[test]
    fn blob_text_refuses_a_path_under_a_symlinked_directory() {
        // The message names the directory that is the link, not the file read through it.
        // `.codescout` itself is a link in the commit; in the second case the link is the
        // second component, so naming the first one (or the whole path) would be wrong.
        type Case<'a> = (&'a [(&'a str, u32, &'a [u8])], &'a str, &'a str);
        let cases: [Case; 2] = [
            (
                &[(".codescout", LINK, b"../shared")],
                ".codescout/repo.toml",
                ".codescout",
            ),
            (
                &[("docs/shared", LINK, b"../x"), ("docs/a.md", FILE, b"a")],
                "docs/shared/repo.toml",
                "docs/shared",
            ),
        ];
        for (entries, rel_path, link) in cases {
            let dir = tempfile::tempdir().unwrap();
            let repo = repo_with(dir.path(), entries);
            let commit = open_commit(&repo, "HEAD").unwrap();
            let err = blob_text(&repo, &commit, rel_path).unwrap_err();
            assert_eq!(
                format!("{err:#}"),
                format!(
                    "{rel_path} in {} lies under a symlinked directory {link}",
                    commit.id()
                )
            );
        }
    }

    #[test]
    fn blob_text_reads_a_regular_file_under_a_directory_and_an_absent_one_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                (".codescout/repo.toml", FILE, b"id = 'x'\n"),
                ("plain", FILE, b"p"),
            ],
        );
        let commit = open_commit(&repo, "HEAD").unwrap();
        assert_eq!(
            blob_text(&repo, &commit, ".codescout/repo.toml").unwrap(),
            Some("id = 'x'\n".to_string())
        );
        assert_eq!(
            blob_text(&repo, &commit, ".codescout/librarian.toml").unwrap(),
            None
        );
        assert_eq!(blob_text(&repo, &commit, "nodir/repo.toml").unwrap(), None);
        // A regular file where a directory is expected is an absent path, not an error.
        assert_eq!(blob_text(&repo, &commit, "plain/repo.toml").unwrap(), None);
    }
    // mutation: type a symlink, a directory, a submodule or a path under a link as a text; read
    // a path under a symlinked directory as absent in `blob_text`; lose `blob_text`'s error for
    // a directory, a submodule or non-UTF-8 bytes.
    #[test]
    fn entry_at_types_every_case_and_blob_text_keeps_its_errors() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with_raw_tree(dir.path(), |repo, root| {
            let blob = repo.blob(b"text").unwrap();
            let bad = repo.blob(&[0xff, 0xfe]).unwrap();
            let link = repo.blob(b"target").unwrap();
            let mut sub = repo.treebuilder(None).unwrap();
            sub.insert("x.md", blob, FILE as i32).unwrap();
            let sub_id = sub.write().unwrap();
            root.insert("ok.md", blob, FILE as i32).unwrap();
            root.insert("bad.md", bad, FILE as i32).unwrap();
            root.insert("link.md", link, LINK as i32).unwrap();
            root.insert("linkdir", link, LINK as i32).unwrap();
            root.insert("dir.md", sub_id, 0o040000).unwrap();
            // A submodule is a commit entry: its object is not in this repository.
            let gitlink = git2::Oid::from_bytes(&[7; 20]).unwrap();
            root.insert("sub.md", gitlink, 0o160000).unwrap();
        });
        let commit = open_commit(&repo, "HEAD").unwrap();
        let at = |p: &str| entry_at(&repo, &commit, p).unwrap();
        assert_eq!(at("ok.md"), EntryAt::Text("text".to_string()));
        assert_eq!(at("dir.md/x.md"), EntryAt::Text("text".to_string()));
        assert_eq!(at("dir.md//x.md"), EntryAt::Text("text".to_string()));
        assert_eq!(at("bad.md"), EntryAt::NotUtf8);
        assert_eq!(at("link.md"), EntryAt::Symlink);
        assert_eq!(at("dir.md"), EntryAt::NotBlob);
        assert_eq!(at("sub.md"), EntryAt::NotBlob);
        for absent in [
            "",
            "absent.md",
            "dir.md/absent.md",
            "ok.md/x.md",
            "sub.md/x.md",
            "linkdir/y.md",
        ] {
            assert_eq!(at(absent), EntryAt::Absent, "{absent:?}");
        }

        let text = |p: &str| blob_text(&repo, &commit, p);
        assert_eq!(text("ok.md").unwrap(), Some("text".to_string()));
        assert_eq!(text("absent.md").unwrap(), None);
        assert_eq!(text("ok.md/x.md").unwrap(), None);
        let id = commit.id();
        assert!(
            text("bad.md")
                .unwrap_err()
                .to_string()
                .contains(&format!("bad.md in {id} is not UTF-8")),
            "non-UTF-8"
        );
        assert_eq!(
            text("link.md").unwrap_err().to_string(),
            format!("link.md in {id} is a symlink (link.md is a link in the commit)")
        );
        assert_eq!(
            text("linkdir/y.md").unwrap_err().to_string(),
            format!("linkdir/y.md in {id} lies under a symlinked directory linkdir")
        );
        for not_a_file in ["dir.md", "sub.md"] {
            assert_eq!(
                text(not_a_file).unwrap_err().to_string(),
                format!("{not_a_file} in {id} is not a file"),
            );
        }
    }

    #[test]
    fn a_markdown_blob_below_files_or_hidden_of_a_box_is_not_scanned() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("docs/boxes/b/b/.hidden/k/notes.md", FILE, b"h"),
                ("docs/boxes/b/b/files/k/readme.md", FILE, b"f"),
                ("docs/boxes/b/b/readme.md", FILE, b"b"),
                ("docs/x/k.md", FILE, b"k"),
            ],
        );
        let space = KeySpace::empty();
        let commit = open_commit(&repo, "HEAD").unwrap();
        let paths = |files: &[ScannedFile]| -> Vec<String> {
            files.iter().map(|f| f.rel_path.clone()).collect()
        };
        let expected = ["docs/boxes/b/b/readme.md", "docs/x/k.md"];
        assert_eq!(
            paths(&scan_commit(&repo, &commit, &space).unwrap()),
            expected
        );
        let asked: BTreeSet<String> = [
            "docs/boxes/b/b/.hidden/k/notes.md",
            "docs/boxes/b/b/files/k/readme.md",
            "docs/boxes/b/b/readme.md",
            "docs/x/k.md",
        ]
        .map(String::from)
        .into();
        assert_eq!(
            paths(&scan_paths(&repo, &commit, &space, &asked).unwrap()),
            expected
        );
    }

    // mutation: classify a path in `scan_paths` other than `scan_commit` does (drop the key-space
    // check, read a link's text, list a directory, a non-`.md` file or a path under a link): the
    // files differ from the scan's.
    #[test]
    fn scan_paths_classifies_as_scan_commit() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(
            dir.path(),
            &[
                ("a.md", FILE, b"a"),
                ("bad.md", FILE, &[0x66, 0xff]),
                ("contrib/c.md", FILE, b"c"),
                ("dir.md/x.md", FILE, b"x"),
                ("docs/deep/b.md", FILE, b"b"),
                ("link.md", LINK, b"a.md"),
                ("linked", LINK, b"docs"),
                ("notes.txt", FILE, b"t"),
            ],
        );
        let space = KeySpace::from_patterns(&["contrib"]).unwrap();
        let commit = open_commit(&repo, "HEAD").unwrap();
        let all = scan_commit(&repo, &commit, &space).unwrap();
        // The premise: every classification the scan makes is here.
        let texts: Vec<(&str, &Result<String, Skip>)> =
            all.iter().map(|f| (f.rel_path.as_str(), &f.text)).collect();
        assert_eq!(
            texts,
            [
                ("a.md", &Ok("a".to_string())),
                ("bad.md", &Err(Skip::NotUtf8)),
                ("contrib/c.md", &Err(Skip::OutsideKeySpace)),
                ("dir.md/x.md", &Ok("x".to_string())),
                ("docs/deep/b.md", &Ok("b".to_string())),
                ("link.md", &Err(Skip::Symlink)),
            ]
        );

        for file in &all {
            let one = BTreeSet::from([file.rel_path.clone()]);
            assert_eq!(
                scan_paths(&repo, &commit, &space, &one).unwrap(),
                std::slice::from_ref(file),
                "{}",
                file.rel_path
            );
        }
        // Paths the scan does not list: a directory (one named like a document too), a missing
        // file, a path under a file and under a link, a file that is not `.md`, an empty path.
        let unlisted: BTreeSet<String> = [
            "",
            "a.md/x.md",
            "dir.md",
            "docs",
            "docs/deep",
            "docs/missing.md",
            "linked/deep/b.md",
            "missing.md",
            "notes.txt",
        ]
        .map(String::from)
        .into();
        assert_eq!(scan_paths(&repo, &commit, &space, &unlisted).unwrap(), []);
        let mut every: BTreeSet<String> = all.iter().map(|f| f.rel_path.clone()).collect();
        every.extend(unlisted);
        assert_eq!(scan_paths(&repo, &commit, &space, &every).unwrap(), all);
    }
}
