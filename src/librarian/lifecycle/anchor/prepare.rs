//! Write-time preparation of anchors: [`prepare`] turns the targets a caller names into hashed
//! anchors, and it is the one function of this module tree that touches the checkout (git and
//! the read door), because a hash may be written only for a file that is committed as it is.

use std::fmt;
use std::path::Path;

use super::{hash_text, parse_target, Anchor, AnchorError, Source};
use crate::librarian::lifecycle::scan::git;
use crate::librarian::read_door;
use crate::util::gitignore::{build_root_gitignore, is_machine_local};

/// Why a target could not be turned into an anchor at write time. Every variant carries the
/// target as it was given (`path#name`, `path.md#heading`, `path.md#@segment` or `path`), and its text names it, so
/// the message a user sees says which of several targets was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrepareError {
    /// The target does not parse, or its text cannot be cut out of the file (no such symbol,
    /// heading or segment, an ambiguous one, a file type with no symbol grammar).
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
    /// Git is told not to look at the file (assume-unchanged or skip-worktree), so `git diff`
    /// cannot show that the file equals `HEAD`.
    Unwatched { target: String },
    /// There is no such file.
    Missing { target: String },
    /// The read door refused the file or the OS could not read it.
    Unreadable { target: String, why: String },
    /// Git could not answer (no commit yet, not a checkout, `git` missing).
    Git { target: String, why: String },
}

impl PrepareError {
    /// True when the refusal is because the file is not committed as it is (`Untracked` or
    /// `Differs`), so committing the file first fixes it. False when the file already equals
    /// `HEAD` (e.g. symbol/heading/segment not found or ambiguous) or cannot be committed as an
    /// anchor (bad target, missing, ignored, outside the root, unwatched, unreadable, git error).
    pub fn needs_commit(&self) -> bool {
        matches!(
            self,
            PrepareError::Untracked { .. } | PrepareError::Differs { .. }
        )
    }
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
            PrepareError::Unwatched { target } => write!(
                f,
                "anchor `{target}`: git is told not to look at the file (assume-unchanged or \
                 skip-worktree), so it cannot show that the file equals HEAD; clear the flag with \
                 `git update-index --no-assume-unchanged --no-skip-worktree -- <file>`, then \
                 anchor it"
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

/// Anchors prepared at write time alongside any `(given, resolved)` pairs where a bare/suffix
/// symbol target resolved to a different canonical full `name_path` (e.g. `path/file.js#helper` ->
/// `path/file.js#<function>/helper`), in order and deduplicated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedAnchors {
    pub anchors: Vec<Anchor>,
    pub resolved: Vec<(String, String)>,
}

/// Turn `targets` (`path#name_path`, `path.md#heading`, `path.md#@segment` or `path`, relative to `root`, the top of a
/// git checkout) into anchors, in order, or refuse the whole call at the first target that cannot
/// be anchored. A target string that repeats an earlier one is dropped (the first stays, order is
/// kept), so one call never writes the same anchor twice. A target is anchored only when the file is committed as it is: tracked (with no
/// assume-unchanged or skip-worktree flag, which `git diff` trusts), not named
/// by `.gitignore`, inside `root`, and equal to `HEAD` in the working tree and in the index. The
/// hash is of the working-tree text, read through the read door (which also refuses a leaf link:
/// git compares the link's own text, not the text of the file it names), and so equals the hash of
/// the committed text.
///
/// Git runs through the scan's `git` builder, which removes the variables that redirect or reshape
/// git (`GIT_DIR`, `GIT_WORK_TREE`, the pathspec switches), so a caller's environment cannot make
/// the checks answer for another repository.
pub fn prepare(root: &Path, targets: &[String]) -> Result<Vec<Anchor>, PrepareError> {
    prepare_with_notes(root, targets).map(|p| p.anchors)
}

/// Like [`prepare`], returning both the hashed anchors and every `(given, resolved)` pair where a
/// bare/suffix symbol target was canonicalized to its full `name_path`, so callers can emit an
/// `understood` note for each resolved target.
pub fn prepare_with_notes(
    root: &Path,
    targets: &[String],
) -> Result<PreparedAnchors, PrepareError> {
    prepare_inner(root, targets, true)
}

/// Like [`prepare`], but matches symbol targets strictly by exact `name_path` (plus `impl`
/// qualifier stripping), with no bare/suffix fallback. Used when re-hashing already-stored anchors
/// (`reaffirm` without `--anchor`, `codescout anchors --reaffirm`) so deleting a top-level symbol
/// never silently rebinds a stored anchor to a nested method of the same name.
pub fn prepare_exact(root: &Path, targets: &[String]) -> Result<Vec<Anchor>, PrepareError> {
    prepare_inner(root, targets, false).map(|p| p.anchors)
}

fn prepare_inner(
    root: &Path,
    targets: &[String],
    allow_suffix: bool,
) -> Result<PreparedAnchors, PrepareError> {
    let ignore = build_root_gitignore(root);
    let door = read_door::for_project(root);
    let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut seen_raw = std::collections::HashSet::new();
    let mut seen_resolved = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut resolved = Vec::new();
    for raw in targets {
        // One file spelled two ways is one anchor: the key is the parsed spelling when it parses.
        let key = parse_target(raw).map_or_else(|_| raw.clone(), |t| t.to_string());
        if !seen_raw.insert(key) {
            continue;
        }
        let (anchor, resolved_pair) =
            prepare_one(root, &real_root, ignore.as_ref(), &door, raw, allow_suffix)?;
        if let Some(pair) = resolved_pair {
            if !resolved.contains(&pair) {
                resolved.push(pair);
            }
        }
        // Also deduplicate after canonical resolution (e.g. `file.js#helper` and
        // `file.js#<function>/helper` resolve to the same canonical target).
        if seen_resolved.insert(anchor.target.to_string()) {
            out.push(anchor);
        }
    }
    Ok(PreparedAnchors {
        anchors: out,
        resolved,
    })
}

fn prepare_one(
    root: &Path,
    real_root: &Path,
    ignore: Option<&ignore::gitignore::Gitignore>,
    door: &read_door::ReadDoor,
    raw: &str,
    allow_suffix: bool,
) -> Result<(Anchor, Option<(String, String)>), PrepareError> {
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
    match indexed(root, path).map_err(git_error)? {
        Indexed::No => {
            return Err(PrepareError::Untracked {
                target: target_string(),
            })
        }
        Indexed::Unwatched => {
            return Err(PrepareError::Unwatched {
                target: target_string(),
            })
        }
        Indexed::Watched => {}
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
    let parsed_str = target.to_string();
    let source = Source::new(&text);
    let (target, cut) = if allow_suffix {
        source.resolve_cut(&target).map_err(anchor_error)?
    } else {
        let cut = source.cut(&target).map_err(anchor_error)?;
        (target, cut)
    };
    let resolved_str = target.to_string();
    let resolved_pair = (resolved_str != parsed_str).then_some((parsed_str, resolved_str));
    Ok((
        Anchor {
            target,
            hash: hash_text(&cut),
        },
        resolved_pair,
    ))
}

/// A literal pathspec for `path`, so a glob character in a file name is not read as a pattern.
fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

/// What the index says of the file `path`: not held, held, or held with a flag that tells git not
/// to look at the working-tree file (assume-unchanged or skip-worktree; `git diff` trusts it).
fn indexed(root: &Path, path: &str) -> Result<Indexed, String> {
    let mut cmd = git(root);
    cmd.args(["ls-files", "-z", "-v", "--cached", "--"])
        .arg(literal(path));
    let out = cmd.output().map_err(|e| format!("cannot run `git`: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    // `-v` puts a tag and a space before each path: `H` for a plain entry, `S` for skip-worktree,
    // a lowercase letter for assume-unchanged.
    let tag = out.stdout.split(|b| *b == 0).find_map(|entry| match entry {
        [tag, b' ', listed @ ..] if listed == path.as_bytes() => Some(*tag),
        _ => None,
    });
    Ok(match tag {
        None => Indexed::No,
        Some(tag) if tag == b'S' || tag.is_ascii_lowercase() => Indexed::Unwatched,
        Some(_) => Indexed::Watched,
    })
}

/// What [`indexed`] found.
#[derive(Debug, PartialEq, Eq)]
enum Indexed {
    No,
    Watched,
    Unwatched,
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

    // mutation: read `git ls-files` without `-v`, so a file git is told not to look at passes the
    // HEAD rule (`git diff` trusts the flag and reports no difference).
    #[test]
    fn prepare_refuses_a_file_git_is_told_not_to_look_at() {
        let (_tmp, root) = repo();
        run_git(&root, &["update-index", "--assume-unchanged", "src/lib.rs"]);
        run_git(&root, &["update-index", "--skip-worktree", "scripts/g.sh"]);
        write(&root, "src/lib.rs", "fn alpha() {\n    9\n}\n");
        write(&root, "scripts/g.sh", "echo edited\n");
        for target in ["src/lib.rs#alpha", "scripts/g.sh"] {
            let err = refused(&root, target);
            assert!(matches!(err, PrepareError::Unwatched { .. }), "{err:?}");
            assert!(err.to_string().contains("--no-assume-unchanged"), "{err}");
        }
        // The flag cleared, the edit shows and the file is refused as it differs.
        run_git(
            &root,
            &["update-index", "--no-assume-unchanged", "src/lib.rs"],
        );
        assert!(matches!(
            refused(&root, "src/lib.rs#alpha"),
            PrepareError::Differs { .. }
        ));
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
            PrepareError::Unwatched { target: t() },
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

    #[test]
    fn prepare_error_needs_commit_is_true_only_for_uncommitted_git_state() {
        let t = || "src/a.rs#f".to_string();
        assert!(PrepareError::Untracked { target: t() }.needs_commit());
        assert!(PrepareError::Differs { target: t() }.needs_commit());
        let clean_or_non_commit = [
            PrepareError::Anchor {
                target: t(),
                error: AnchorError::SymbolNotFound {
                    name_path: "f".into(),
                },
            },
            PrepareError::Anchor {
                target: t(),
                error: AnchorError::SymbolAmbiguous {
                    path: "src/a.rs".into(),
                    name_path: "f".into(),
                    lines: vec![1, 2],
                    candidates: vec!["A/f".into(), "B/f".into()],
                },
            },
            PrepareError::Anchor {
                target: t(),
                error: AnchorError::HeadingNotFound {
                    heading: "H".into(),
                },
            },
            PrepareError::Anchor {
                target: t(),
                error: AnchorError::SegmentNotFound { name: "s".into() },
            },
            PrepareError::Anchor {
                target: t(),
                error: AnchorError::BadForm("bad".into()),
            },
            PrepareError::Anchor {
                target: t(),
                error: AnchorError::NoGrammar {
                    path: "a.txt".into(),
                },
            },
            PrepareError::Anchor {
                target: t(),
                error: AnchorError::Unparsable {
                    path: "a.rs".into(),
                    why: "parse".into(),
                },
            },
            PrepareError::Outside { target: t() },
            PrepareError::Ignored { target: t() },
            PrepareError::Unwatched { target: t() },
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
        for err in clean_or_non_commit {
            assert!(!err.needs_commit(), "should not suggest commit: {err:?}");
        }
    }

    #[test]
    fn prepare_canonicalizes_and_deduplicates_bare_and_full_iife_spellings() {
        let (_tmp, root) = repo();
        write(
            &root,
            "path/file.js",
            "(() => {\n    function helper() {\n        return 1;\n    }\n})();\n",
        );
        run_git(&root, &["add", "path/file.js"]);
        run_git(&root, &["commit", "-q", "-m", "add iife"]);

        let got = prepare_with_notes(
            &root,
            &[
                "path/file.js#helper".to_string(),
                "path/file.js#<function>/helper".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(
            got.anchors.len(),
            1,
            "both spellings collapse to one anchor: {got:?}"
        );
        assert_eq!(
            got.anchors[0].target.to_string(),
            "path/file.js#<function>/helper"
        );
        assert_eq!(
            got.anchors[0].hash,
            hash_text("    function helper() {\n        return 1;\n    }")
        );
        assert_eq!(
            got.resolved,
            vec![(
                "path/file.js#helper".to_string(),
                "path/file.js#<function>/helper".to_string(),
            )]
        );

        // Passing the exact canonical path records no resolution note.
        let exact =
            prepare_with_notes(&root, &["path/file.js#<function>/helper".to_string()]).unwrap();
        assert!(exact.resolved.is_empty(), "{exact:?}");

        // `prepare_exact` (used for stored-anchor reaffirm) refuses a bare suffix and never
        // rebinds a removed top-level symbol to a nested method of the same name.
        let err = prepare_exact(&root, &["path/file.js#helper".to_string()]).unwrap_err();
        assert!(
            matches!(
                err,
                PrepareError::Anchor {
                    error: AnchorError::SymbolNotFound { .. },
                    ..
                }
            ),
            "{err:?}"
        );
    }
}
