//! Scan a git checkout into lifecycle findings: the one place of the lifecycle core that
//! touches the filesystem and git. It lists the Markdown files (and everything under
//! `docs/boxes`) that git knows or would add, reads them through the read door, and hands the
//! texts to the pure `LifecycleTree::build` and `check`.
//!
//! The listing is git's, not a directory walk: it honours `.gitignore`, and it includes a new
//! file that was never `git add`ed. Every `.md` file of the repository is read, not only
//! the trackers, because `closed:` dates come from any input document (a bug under
//! `docs/issues/` that an entry cites).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, bail};
use chrono::NaiveDate;
use serde::Serialize;

use super::checks::{check, CheckPolicy, Finding};
use super::layout::{entry_files_of, is_box_support_path, BOXES_DIR};
use super::tree::{DocInput, LifecycleTree};
use crate::librarian::read_door::{self, ReadError};
use crate::util::git_env::GIT_REDIRECTING_ENV;

/// A listed file that was left out of the scan, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SkippedDoc {
    pub rel_path: String,
    pub reason: String,
}

/// The documents of a checkout, and the listed files that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedDocs {
    pub docs: Vec<DocInput>,
    pub skipped: Vec<SkippedDoc>,
}

/// The findings over a checkout, and the files the scan skipped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LifecycleReport {
    pub findings: Vec<Finding>,
    pub skipped: Vec<SkippedDoc>,
}

/// `git` run against `root`, with the variables removed that change what the scan's two commands
/// (`rev-parse --show-toplevel`, `ls-files`) see.
///
/// - The six names of `GIT_REDIRECTING_ENV` change which repository, work tree, index, object
///   store or prefix git uses. Measured on `ls-files` only: with `GIT_COMMON_DIR` set to another
///   repository, `ls-files --exclude-standard` reads that repository's `info/exclude`, so an
///   untracked file it excludes is not listed (tracked files stay listed); `GIT_PREFIX=sub/` and
///   a valid other `GIT_OBJECT_DIRECTORY` change nothing; an invalid `GIT_OBJECT_DIRECTORY` makes
///   git exit 128 with "not a git repository".
/// - `GIT_LITERAL_PATHSPECS` reads the whole pathspec as a literal name, and
///   `GIT_NOGLOB_PATHSPECS` reads `*.md` as a literal name (the `:(icase)` magic is still
///   parsed): with either, `ls-files` lists only the files under `docs/boxes`.
/// - `GIT_GLOB_PATHSPECS`: `ls-files` lists no Markdown file in a subfolder outside
///   `docs/boxes`.
pub(super) fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(root);
    for var in GIT_REDIRECTING_ENV.iter().chain(&PATHSPEC_ENV) {
        cmd.env_remove(var);
    }
    cmd
}

/// The three pathspec variables that shrink the scan's `ls-files` listing; `git` removes them next
/// to `GIT_REDIRECTING_ENV`. `GIT_ICASE_PATHSPECS` is not among them: the Markdown pathspec
/// already carries `:(icase)`, and the variable leaves this listing unchanged on the measured
/// fixture.
const PATHSPEC_ENV: [&str; 3] = [
    "GIT_LITERAL_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
];

/// Builds the `git` command a scan runs against a directory. Production passes [`git`]; a test
/// passes one that also shuts out the machine's git configuration.
pub(super) type GitFor<'a> = &'a dyn Fn(&Path) -> Command;

/// Run `cmd` and return its stdout. A failed run is an error whose own message says what was
/// attempted and why it failed (git's stderr, or the OS error): a tool returns only the
/// outermost message, so nothing is left to a `.context()` above it.
fn stdout_of(mut cmd: Command, what: &str) -> anyhow::Result<Vec<u8>> {
    let out = cmd
        .output()
        .map_err(|e| anyhow!("cannot {what}: cannot run `git`: {e}"))?;
    if !out.status.success() {
        bail!(
            "cannot {what}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}

/// `project_root` must be the top of its checkout: git prints paths relative to its working
/// directory, so one run from a subdirectory would hand back paths that are not repo-relative.
pub(super) fn require_top_level(project_root: &Path, git_for: GitFor) -> anyhow::Result<()> {
    let shown = project_root.display();
    let mut cmd = git_for(project_root);
    cmd.args(["rev-parse", "--show-toplevel"]);
    let out = stdout_of(cmd, &format!("determine the git top level of `{shown}`"))?;
    let top = String::from_utf8(out)
        .map_err(|_| anyhow!("the git top level of `{shown}` is not UTF-8"))?
        .trim_end_matches('\n')
        .to_string();
    let top = PathBuf::from(&top)
        .canonicalize()
        .map_err(|e| anyhow!("cannot resolve the git top level `{top}` of `{shown}`: {e}"))?;
    let root = project_root
        .canonicalize()
        .map_err(|e| anyhow!("cannot resolve `{shown}`: {e}"))?;
    if top != root {
        bail!(
            "`{}` is not the top level of its git checkout (that is `{}`); \
             scan the top level",
            root.display(),
            top.display()
        );
    }
    Ok(())
}

/// The repo-relative paths git lists: tracked or untracked, not ignored, sorted and without
/// duplicates (git lists a path with a merge conflict once per stage), entry files of a
/// collection included.
fn listed_paths(project_root: &Path, git_for: GitFor) -> anyhow::Result<Vec<String>> {
    let mut cmd = git_for(project_root);
    cmd.args([
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
        ":(icase)*.md",
        BOXES_DIR,
    ]);
    let bytes = stdout_of(
        cmd,
        &format!("list the files of `{}`", project_root.display()),
    )?;
    let mut paths = BTreeSet::new();
    for raw in bytes.split(|b| *b == 0).filter(|p| !p.is_empty()) {
        let path = std::str::from_utf8(raw).map_err(|_| {
            anyhow!(
                "cannot scan `{}`: a listed path is not UTF-8: {}",
                project_root.display(),
                String::from_utf8_lossy(raw)
            )
        })?;
        paths.insert(path.to_string());
    }
    Ok(paths.into_iter().collect())
}

/// [`listed_paths`] without the entry files of a collection.
fn list_paths(project_root: &Path, git_for: GitFor) -> anyhow::Result<Vec<String>> {
    // Entry files of a collection (`files/`, `.hidden/`) are not documents.
    Ok(listed_paths(project_root, git_for)?
        .into_iter()
        .filter(|path| !is_box_support_path(path))
        .collect())
}

/// The repo-relative paths of the checkout at `root` that git lists, tracked or untracked and not
/// ignored: every Markdown file and every file under `docs/boxes`, without the entry files of a
/// collection (below its `files/` and `.hidden/` folders), which are no documents. Reads no file.
/// `root` must be the top level of its checkout, else an error: from a folder below it git lists
/// only that subtree.
pub(crate) fn list_checkout_paths(root: &Path) -> anyhow::Result<Vec<String>> {
    list_checkout_paths_with(root, &git)
}

fn list_checkout_paths_with(root: &Path, git_for: GitFor) -> anyhow::Result<Vec<String>> {
    require_top_level(root, git_for)?;
    list_paths(root, git_for)
}

/// [`list_checkout_paths`] with the entry files of a collection: the files that can cite a key, where
/// `list_checkout_paths` gives the documents that can hold one.
pub(crate) fn list_checkout_paths_and_entry_files(root: &Path) -> anyhow::Result<Vec<String>> {
    require_top_level(root, &git)?;
    listed_paths(root, &git)
}

/// The files of the checkout at `root` that can cite a key: the Markdown that [`list_checkout_paths_and_entry_files`]
/// lists, that lies in `space` (the key space the caller loaded), and that is not a local entry file
/// (below `.hidden/`, which is never committed). A committed entry file (below `files/`) and a
/// committed file below a `scripts/` folder are candidates: both can cite a key. Sorted. Whether a listed file is on disk, and which file the caller sets aside, are
/// the caller's. The one listing both the key-citation rewrite of `doc(move)` and the citers
/// refusal of `doc(rekey_prefix)` scan, so the scope of the refusal cannot drift from the scope of
/// the rewrite. `root` must be the top level of its checkout.
pub(crate) fn key_space_markdown_candidates(
    root: &Path,
    space: &crate::librarian::identity::key_space::KeySpace,
) -> anyhow::Result<Vec<String>> {
    Ok(list_checkout_paths_and_entry_files(root)?
        .into_iter()
        .filter(|p| p.to_ascii_lowercase().ends_with(".md"))
        .filter(|p| !space.is_outside(p))
        .filter(|p| entry_files_of(p).is_none_or(|f| !f.hidden))
        .collect())
}

/// The documents of the checkout at `git_root` that hold `key` (E4c2-R6 (b)), as repo-relative `/`
/// paths, sorted: the paths [`list_checkout_paths`] gives (tracked or untracked, not
/// ignored) whose `key_of` is `key`, without the paths the repository's key-space file puts outside
/// the key space (they hold no key: the derived index skips them). `git_root` must be the top level
/// of its checkout, else an error; an unreadable key-space file is an error too. Two git processes;
/// reads no document but the key-space file.
///
/// A write result calls it once for the document it wrote. A file git does not list (an ignored
/// path, a file inside a nested repository) is not among the holders even when it has the key, so
/// the caller asks whether its own path is, not only how many there are.
pub(crate) fn key_holders_in_checkout(
    git_root: &Path,
    key: &crate::librarian::identity::key::Key,
) -> anyhow::Result<Vec<String>> {
    #[cfg(test)]
    count_listing(git_root);
    key_holders_in_checkout_with(git_root, key, &git)
}

fn key_holders_in_checkout_with(
    git_root: &Path,
    key: &crate::librarian::identity::key::Key,
    git_for: GitFor,
) -> anyhow::Result<Vec<String>> {
    use crate::librarian::identity::{key::key_of, key_space};
    let paths = list_checkout_paths_with(git_root, git_for)?;
    let space = key_space::load(git_root)?;
    Ok(paths
        .into_iter()
        .filter(|p| !space.is_outside(p))
        .filter(|p| key_of(p).is_ok_and(|k| &k == key))
        .collect())
}

/// How often [`key_holders_in_checkout`] was asked about each root, in this process. Keyed by the
/// root it was given, not one counter: tests run in parallel in one process, each in its own temp
/// checkout.
#[cfg(test)]
static LISTINGS: std::sync::Mutex<std::collections::BTreeMap<PathBuf, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(test)]
fn count_listing(root: &Path) {
    *LISTINGS
        .lock()
        .unwrap()
        .entry(root.to_path_buf())
        .or_default() += 1;
}

/// How often [`key_holders_in_checkout`] has been asked about `root` (a test reads the difference).
#[cfg(test)]
pub(crate) fn key_listings_of(root: &Path) -> usize {
    LISTINGS.lock().unwrap().get(root).copied().unwrap_or(0)
}

fn is_markdown(rel_path: &str) -> bool {
    rel_path.to_ascii_lowercase().ends_with(".md")
}

pub(super) fn is_tracker_file(rel_path: &str) -> bool {
    rel_path
        .strip_prefix(BOXES_DIR)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// The text of a read error without the machine's paths: the read door names a file by its
/// absolute path, and a tool's error or a `skipped` row should read the same on every machine.
/// The file's own `<root>/<rel_path>: ` prefix goes (the caller names the file), and any other
/// path under a root loses its `<root>/`.
pub(super) fn portable_reason(e: &ReadError, roots: &[&Path], rel_path: &str) -> String {
    let mut text = e.to_string();
    for root in roots {
        let root = root.display();
        text = text.replace(&format!("{root}/{rel_path}: "), "");
        text = text.replace(&format!("{root}/"), "");
    }
    text
}

/// Read every Markdown file of the checkout at `project_root`, and every file under
/// `docs/boxes`, as [`DocInput`]s with repo-relative `/` paths.
///
/// - `project_root` must be the top level of a git checkout, else an error.
/// - A file that is gone from disk but still listed (deleted, not yet staged) is skipped.
/// - Any other failed read is an error naming the path when the file is under `docs/boxes`,
///   and a skip otherwise: outside the trackers a document only supplies a `closed:` date.
/// - A non-Markdown file under `docs/boxes` gets empty text; `place` refuses it by name.
/// - An error message names the path and the cause itself: a tool returns only the outermost
///   message of an error.
pub fn load_docs(project_root: &Path) -> anyhow::Result<LoadedDocs> {
    load_docs_with(project_root, &git)
}

fn load_docs_with(project_root: &Path, git_for: GitFor) -> anyhow::Result<LoadedDocs> {
    require_top_level(project_root, git_for)?;
    let paths = list_paths(project_root, git_for)?;
    let door = read_door::for_project(project_root);
    let canonical_root = project_root.canonicalize().ok();
    let roots: Vec<&Path> = std::iter::once(project_root)
        .chain(canonical_root.as_deref())
        .collect();
    let mut docs = Vec::with_capacity(paths.len());
    let mut skipped = Vec::new();
    for rel_path in paths {
        if !is_markdown(&rel_path) {
            docs.push(DocInput {
                rel_path,
                text: String::new(),
            });
            continue;
        }
        match door.text(&project_root.join(&rel_path)) {
            Ok(text) => docs.push(DocInput { rel_path, text }),
            Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                skipped.push(SkippedDoc {
                    rel_path,
                    reason: "not on disk".to_string(),
                });
            }
            Err(e) if is_tracker_file(&rel_path) => {
                bail!(
                    "cannot read tracker file `{rel_path}`: {}; \
                     the scan stops rather than skip it",
                    portable_reason(&e, &roots, &rel_path)
                );
            }
            Err(e) => {
                let reason = portable_reason(&e, &roots, &rel_path);
                skipped.push(SkippedDoc { rel_path, reason });
            }
        }
    }
    Ok(LoadedDocs { docs, skipped })
}

/// [`load_docs`], then `LifecycleTree::build`, then `check`.
pub fn lifecycle_findings(
    project_root: &Path,
    today: NaiveDate,
    policy: &CheckPolicy,
) -> anyhow::Result<LifecycleReport> {
    lifecycle_findings_with(project_root, today, policy, &git)
}

fn lifecycle_findings_with(
    project_root: &Path,
    today: NaiveDate,
    policy: &CheckPolicy,
    git_for: GitFor,
) -> anyhow::Result<LifecycleReport> {
    let LoadedDocs { docs, skipped } = load_docs_with(project_root, git_for)?;
    let tree = LifecycleTree::build(docs);
    Ok(LifecycleReport {
        findings: check(&tree, today, policy),
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::checks::CollectionProblem;
    use crate::librarian::lifecycle::testkit::{d, doc, entry, k, LEDGER};

    const BUG: &str = "---\nkind: bug\nstatus: fixed\nclosed: 2026-10-06\n---\n";
    const LEDGER_README: &str = "docs/boxes/l/l/readme.md";
    const CITER: &str = "docs/boxes/l/l/2026-10-01-cites-a-fixed-bug.md";

    /// `git` for a fixture: the production builder, with the machine's git configuration shut
    /// out. This machine signs commits (`commit.gpgsign`), and a global ignore file or
    /// `init.templateDir` would change what the fixture lists.
    fn hermetic(dir: &Path) -> Command {
        let mut cmd = git(dir);
        cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            // Where git looks for its default global ignore file.
            .env("XDG_CONFIG_HOME", dir)
            // The assertions on git's error text need its English messages; `LC_ALL=C` makes
            // git ignore `LANGUAGE`, which would otherwise select an installed catalog.
            .env("LC_ALL", "C");
        cmd
    }

    /// [`load_docs`] through the hermetic `git`.
    fn load(root: &Path) -> anyhow::Result<LoadedDocs> {
        load_docs_with(root, &hermetic)
    }

    /// [`lifecycle_findings`] through the hermetic `git`.
    fn findings(
        root: &Path,
        today: NaiveDate,
        policy: &CheckPolicy,
    ) -> anyhow::Result<LifecycleReport> {
        lifecycle_findings_with(root, today, policy, &hermetic)
    }

    /// A fixture directory that is a git checkout.
    fn checkout() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        run_git(dir.path(), &["-c", "init.defaultBranch=main", "init", "-q"]);
        dir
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

    fn rel_paths(loaded: &LoadedDocs) -> Vec<&str> {
        loaded.docs.iter().map(|d| d.rel_path.as_str()).collect()
    }

    /// The candidates of a key-citation scan: Markdown that lies in the key space and is not a
    /// hidden entry file. A non-Markdown file (git lists every file below `docs/boxes`), a path the
    /// key-space file puts outside the key space and a `.hidden/` entry file are each left out; an
    /// ordinary document and a committed entry file (`files/`) are in.
    // mutation: drop one of the three filters of `key_space_markdown_candidates`.
    #[test]
    fn the_key_space_candidates_are_markdown_in_the_key_space_without_hidden_entry_files() {
        let dir = checkout();
        let root = dir.path();
        write(
            root,
            ".codescout/key-space.toml",
            "exclude = [\"contrib\"]\n",
        );
        for rel in [
            "docs/a.md",
            "docs/b.MD",
            "contrib/evidence.md",
            "docs/boxes/b/c/files/e/entry.md",
            "docs/boxes/b/c/files/e/data.txt",
            "docs/boxes/b/c/scripts/README.md",
            "docs/boxes/b/c/.hidden/e/local.md",
        ] {
            write(root, rel, "# x\n");
        }
        let space = crate::librarian::identity::key_space::load(root).unwrap();

        let candidates = key_space_markdown_candidates(root, &space).unwrap();

        assert_eq!(
            candidates,
            [
                "docs/a.md",
                "docs/b.MD",
                "docs/boxes/b/c/files/e/entry.md",
                "docs/boxes/b/c/scripts/README.md"
            ]
        );
    }

    fn cites_a_fixed_bug() -> String {
        entry("open", "", "**Rests on:** [[2026-10-05-the-bug]]\n")
    }

    #[test]
    fn a_new_unstaged_entry_is_scanned() {
        let dir = checkout();
        write(dir.path(), LEDGER_README, LEDGER);
        write(
            dir.path(),
            "docs/boxes/l/l/2026-10-01-waits.md",
            &entry("waiting", "revisit_by: 2026-11-01\n", ""),
        );
        // Nothing was ever `git add`ed.
        let loaded = load(dir.path()).unwrap();
        assert_eq!(
            rel_paths(&loaded),
            ["docs/boxes/l/l/2026-10-01-waits.md", LEDGER_README]
        );
        let report = findings(dir.path(), d("2026-11-11"), &CheckPolicy::default()).unwrap();
        assert!(report.findings.contains(&Finding::RevisitDue {
            entry: k("2026-10-01-waits"),
            revisit_by: d("2026-11-01"),
        }));
        assert!(report.skipped.is_empty());
    }

    #[test]
    fn the_files_and_hidden_folders_of_a_box_are_neither_scanned_nor_key_holders() {
        use crate::librarian::identity::key::Key;
        let dir = checkout();
        let root = dir.path().canonicalize().unwrap();
        write(&root, LEDGER_README, LEDGER);
        write(&root, "docs/boxes/l/l/files/k/readme.md", "# k\n");
        write(&root, "docs/boxes/l/l/files/k/a.pdf", "%PDF\n");
        write(&root, "docs/boxes/l/l/.hidden/k/b.md", "# b\n");
        let loaded = load(&root).unwrap();
        assert_eq!(rel_paths(&loaded), [LEDGER_README]);
        let k_holders =
            key_holders_in_checkout_with(&root, &Key::parse("k").unwrap(), &hermetic).unwrap();
        assert!(k_holders.is_empty(), "{k_holders:?}");
        let findings = findings(&root, d("2026-11-11"), &CheckPolicy::default()).unwrap();
        assert!(findings.skipped.is_empty(), "{:?}", findings.skipped);
    }

    #[test]
    fn a_gitignored_file_is_not_scanned() {
        let dir = checkout();
        write(dir.path(), ".gitignore", "ignored.md\n");
        write(dir.path(), "ignored.md", "# ignored\n");
        write(dir.path(), "kept.md", "# kept\n");
        let loaded = load(dir.path()).unwrap();
        assert_eq!(rel_paths(&loaded), ["kept.md"]);
    }
    /// The paths the key check compares: tracked and untracked Markdown files and every file under
    /// `docs/boxes`, not an ignored one.
    #[test]
    fn checkout_paths_are_the_tracked_and_untracked_files_and_not_the_ignored_ones() {
        let dir = checkout();
        write(dir.path(), "docs/issues/tracked.md", "# t\n");
        run_git(dir.path(), &["add", "docs/issues/tracked.md"]);
        run_git(dir.path(), &["commit", "-q", "-m", "one"]);
        write(dir.path(), ".gitignore", "ignored.md\n");
        write(dir.path(), "ignored.md", "# ignored\n");
        write(dir.path(), "docs/untracked.md", "# u\n");
        write(dir.path(), "docs/boxes/l/l/notes.txt", "x");
        write(dir.path(), "src/lib.rs", "");

        let paths = list_checkout_paths_with(dir.path(), &hermetic).unwrap();

        assert_eq!(
            paths,
            [
                "docs/boxes/l/l/notes.txt",
                "docs/issues/tracked.md",
                "docs/untracked.md",
            ]
        );
    }

    /// From a folder below the top level git would list only that subtree, so the listing is
    /// refused there.
    #[test]
    fn checkout_paths_refuse_a_root_below_the_top_level() {
        let dir = checkout();
        write(dir.path(), "sub/a.md", "# a\n");

        let err = list_checkout_paths_with(&dir.path().join("sub"), &hermetic).unwrap_err();

        assert!(err.to_string().contains("is not the top level"), "{err:#}");
    }
    /// The holders of a key are the listed paths whose `key_of` is the key, tracked or untracked, and
    /// not a path the key-space file excludes, an ignored path or a path with another key. The
    /// control (`docs/x.md` alone outside `contrib`) shows the excluded holder is left out by the key
    /// space and not missed by the listing. A root below the top level is an error.
    #[test]
    fn key_holders_in_checkout_ignores_outside_key_space_paths() {
        use crate::librarian::identity::key::Key;
        let dir = checkout();
        let root = dir.path().canonicalize().unwrap();
        write(&root, "docs/x.md", "# tracked\n");
        run_git(&root, &["add", "docs/x.md"]);
        run_git(&root, &["commit", "-q", "-m", "one"]);
        write(&root, "notes/x.md", "# untracked\n");
        write(&root, "contrib/x.md", "# outside the key space\n");
        write(&root, ".gitignore", "ignored/\n");
        write(&root, "ignored/x.md", "# ignored\n");
        write(&root, "docs/y.md", "# another key\n");
        let x = Key::parse("x").unwrap();

        let holders = |root: &Path| key_holders_in_checkout_with(root, &x, &hermetic).unwrap();
        assert_eq!(
            holders(&root),
            ["contrib/x.md", "docs/x.md", "notes/x.md"],
            "control: no key-space file yet"
        );
        write(
            &root,
            ".codescout/key-space.toml",
            "exclude = [\"contrib\"]\n",
        );
        assert_eq!(
            holders(&root),
            ["docs/x.md", "notes/x.md"],
            "contrib/x.md is outside the key space"
        );
        assert_eq!(
            key_holders_in_checkout_with(&root, &Key::parse("y").unwrap(), &hermetic).unwrap(),
            ["docs/y.md"]
        );

        let err = key_holders_in_checkout_with(&root.join("docs"), &x, &hermetic).unwrap_err();
        assert!(err.to_string().contains("is not the top level"), "{err:#}");
    }

    #[test]
    fn a_cited_closed_target_outside_docs_trackers_is_dated() {
        let dir = checkout();
        write(dir.path(), LEDGER_README, LEDGER);
        write(dir.path(), CITER, &cites_a_fixed_bug());
        write(dir.path(), "docs/issues/2026-10-05-the-bug.md", BUG);
        let report = findings(dir.path(), d("2026-11-11"), &CheckPolicy::default()).unwrap();
        assert!(
            report.findings.contains(&Finding::CitedTargetClosed {
                entry: k("2026-10-01-cites-a-fixed-bug"),
                target: k("2026-10-05-the-bug"),
                closed: d("2026-10-06"),
            }),
            "{:?}",
            report.findings
        );
    }

    #[test]
    fn an_upper_case_extension_is_read_as_markdown() {
        let dir = checkout();
        let text = entry("open", "", "body\n");
        write(dir.path(), "docs/boxes/l/l/2026-10-01-x.MD", &text);
        // Outside docs/boxes only the `:(icase)*.md` pathspec lists it.
        write(dir.path(), "docs/issues/Bug.MD", BUG);
        let loaded = load(dir.path()).unwrap();
        assert_eq!(
            loaded.docs,
            [
                doc("docs/boxes/l/l/2026-10-01-x.MD", &text),
                doc("docs/issues/Bug.MD", BUG)
            ]
        );
    }

    #[test]
    fn a_non_markdown_file_under_the_lifecycle_folders_gives_collection_invalid() {
        let dir = checkout();
        write(dir.path(), LEDGER_README, LEDGER);
        write(dir.path(), "docs/boxes/l/l/notes.txt", "scratch\n");
        write(dir.path(), "docs/issues/outside.txt", "scratch\n");
        let loaded = load(dir.path()).unwrap();
        assert_eq!(
            rel_paths(&loaded),
            ["docs/boxes/l/l/notes.txt", LEDGER_README]
        );
        assert_eq!(loaded.docs[0].text, "");
        let report = findings(dir.path(), d("2026-11-11"), &CheckPolicy::default()).unwrap();
        assert!(
            report.findings.contains(&Finding::CollectionInvalid {
                subject: "docs/boxes/l/l/notes.txt".into(),
                problem: CollectionProblem::NotMarkdown,
            }),
            "{:?}",
            report.findings
        );
    }

    #[test]
    fn a_file_deleted_but_not_staged_is_skipped_not_fatal() {
        let dir = checkout();
        write(dir.path(), "gone.md", "# gone\n");
        write(dir.path(), "kept.md", "# kept\n");
        run_git(dir.path(), &["add", "gone.md", "kept.md"]);
        std::fs::remove_file(dir.path().join("gone.md")).unwrap();
        let loaded = load(dir.path()).unwrap();
        assert_eq!(rel_paths(&loaded), ["kept.md"]);
        assert_eq!(
            loaded.skipped,
            [SkippedDoc {
                rel_path: "gone.md".into(),
                reason: "not on disk".into()
            }]
        );
    }

    #[test]
    fn a_box_entry_renamed_but_not_staged_is_skipped_not_fatal() {
        let dir = checkout();
        let old = "docs/boxes/l/l/2026-10-01-x.md";
        let new = "docs/boxes/l/l/2026-10-02-x.md";
        write(dir.path(), LEDGER_README, LEDGER);
        write(dir.path(), old, &entry("fixed", "closed: 2026-10-02\n", ""));
        run_git(dir.path(), &["add", LEDGER_README, old]);
        // A plain `mv` before `git add`: the index still lists the old path.
        std::fs::create_dir_all(dir.path().join(new).parent().unwrap()).unwrap();
        std::fs::rename(dir.path().join(old), dir.path().join(new)).unwrap();
        let loaded = load(dir.path()).unwrap();
        assert_eq!(rel_paths(&loaded), [new, LEDGER_README]);
        assert_eq!(
            loaded.skipped,
            [SkippedDoc {
                rel_path: old.into(),
                reason: "not on disk".into()
            }]
        );
    }

    #[test]
    fn a_non_utf8_tracker_file_is_an_error_naming_its_path() {
        let dir = checkout();
        let rel = "docs/boxes/l/l/2026-10-01-bad.md";
        std::fs::create_dir_all(dir.path().join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.path().join(rel), [0xff, 0xfe, b'\n']).unwrap();
        // A tool returns `err.to_string()` alone, so the path and the cause are in it.
        let msg = load(dir.path()).unwrap_err().to_string();
        assert!(
            msg.starts_with(&format!("cannot read tracker file `{rel}`: ")),
            "{msg}"
        );
        assert!(msg.contains("invalid utf-8"), "{msg}");
        // The path is named once, and the machine's directory is not in the text.
        assert_eq!(msg.matches(rel).count(), 1, "{msg}");
        let root = dir.path().display().to_string();
        assert!(!msg.contains(&root), "{msg}");
        assert!(msg.ends_with("the scan stops rather than skip it"), "{msg}");
    }

    #[test]
    fn a_non_utf8_file_outside_docs_trackers_is_skipped() {
        let dir = checkout();
        std::fs::create_dir_all(dir.path().join("docs/issues")).unwrap();
        std::fs::write(dir.path().join("docs/issues/bad.md"), [0xff, 0xfe, b'\n']).unwrap();
        write(dir.path(), "docs/issues/ok.md", "# ok\n");
        let loaded = load(dir.path()).unwrap();
        assert_eq!(rel_paths(&loaded), ["docs/issues/ok.md"]);
        assert_eq!(loaded.skipped.len(), 1);
        assert_eq!(loaded.skipped[0].rel_path, "docs/issues/bad.md");
        let reason = &loaded.skipped[0].reason;
        assert!(reason.contains("invalid utf-8"), "{reason}");
        // Portable: no directory of this machine.
        assert!(
            !reason.contains(&dir.path().display().to_string()),
            "{reason}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_read_error_that_names_a_path_is_stripped_of_this_machine_s_directory() {
        use std::os::unix::fs::PermissionsExt;
        let dir = checkout();
        let outside = "docs/issues/secret.md";
        let tracker = "docs/boxes/l/l/2026-10-01-secret.md";
        for rel in [outside, tracker] {
            write(dir.path(), rel, "# secret\n");
            let path = dir.path().join(rel);
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        if std::fs::read(dir.path().join(outside)).is_ok() {
            return; // root reads a mode-000 file: nothing to observe
        }
        let root = dir.path().display().to_string();

        // Outside the trackers: skipped, and the reason is portable.
        std::fs::remove_file(dir.path().join(tracker)).unwrap();
        let loaded = load(dir.path()).unwrap();
        let reason = &loaded.skipped[0].reason;
        assert_eq!(loaded.skipped[0].rel_path, outside);
        assert!(reason.contains("Permission denied"), "{reason}");
        assert!(!reason.contains(&root), "{reason}");
        assert!(!reason.contains(outside), "{reason}");

        // Under the trackers: an error that names the file once, and not this machine's directory.
        write(dir.path(), tracker, "# secret\n");
        std::fs::set_permissions(
            dir.path().join(tracker),
            std::fs::Permissions::from_mode(0o000),
        )
        .unwrap();
        let msg = load(dir.path()).unwrap_err().to_string();
        assert!(msg.contains("Permission denied"), "{msg}");
        assert_eq!(msg.matches(tracker).count(), 1, "{msg}");
        assert!(!msg.contains(&root), "{msg}");
    }

    #[test]
    fn a_sibling_folder_of_the_trackers_is_not_a_tracker_folder() {
        let dir = checkout();
        std::fs::create_dir_all(dir.path().join("docs/trackers-old")).unwrap();
        std::fs::write(
            dir.path().join("docs/trackers-old/bad.md"),
            [0xff, 0xfe, b'\n'],
        )
        .unwrap();
        let loaded = load(dir.path()).unwrap();
        assert!(loaded.docs.is_empty());
        assert_eq!(loaded.skipped.len(), 1);
        assert_eq!(loaded.skipped[0].rel_path, "docs/trackers-old/bad.md");
    }

    #[cfg(unix)]
    #[test]
    #[cfg_attr(
        target_os = "macos",
        ignore = "APFS refuses a non-UTF-8 file name (EILSEQ); see FS_KEEPS_NON_UTF8_NAMES"
    )]
    fn a_listed_path_that_is_not_utf8_is_an_error() {
        use std::os::unix::ffi::OsStrExt;
        let dir = checkout();
        let name = std::ffi::OsStr::from_bytes(b"bad-\xff.md");
        std::fs::write(dir.path().join(name), "# x\n").unwrap();
        let msg = load(dir.path()).unwrap_err().to_string();
        assert!(msg.contains("a listed path is not UTF-8"), "{msg}");
        assert!(msg.contains(&dir.path().display().to_string()), "{msg}");
    }

    #[test]
    fn a_merge_conflicted_path_is_loaded_once() {
        let dir = checkout();
        let root = dir.path();
        write(root, "notes.md", "base\n");
        run_git(root, &["add", "notes.md"]);
        run_git(root, &["commit", "-q", "-m", "base"]);
        run_git(root, &["checkout", "-q", "-b", "other"]);
        write(root, "notes.md", "other\n");
        run_git(root, &["commit", "-q", "-am", "other"]);
        run_git(root, &["checkout", "-q", "main"]);
        write(root, "notes.md", "main\n");
        run_git(root, &["commit", "-q", "-am", "main"]);
        let merge = hermetic(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(["merge", "other"])
            .output()
            .unwrap();
        assert!(!merge.status.success(), "the merge must conflict");
        // The fixture really lists the path three times (one per stage).
        let mut unmerged = hermetic(root);
        unmerged.args(["ls-files", "-u", "--", "notes.md"]);
        let unmerged = stdout_of(unmerged, "list unmerged files").unwrap();
        assert_eq!(
            unmerged
                .split(|b| *b == b'\n')
                .filter(|l| !l.is_empty())
                .count(),
            3
        );

        let loaded = load(root).unwrap();
        assert_eq!(rel_paths(&loaded), ["notes.md"]);
        assert!(loaded.docs[0].text.contains("<<<<<<<"));
    }

    #[test]
    fn a_directory_that_is_not_the_top_level_is_an_error() {
        let dir = checkout();
        write(dir.path(), "sub/a.md", "# a\n");
        let msg = load(&dir.path().join("sub")).unwrap_err().to_string();
        assert!(msg.contains("is not the top level"), "{msg}");
        assert!(msg.contains("scan the top level"), "{msg}");
    }

    #[test]
    fn a_directory_that_is_not_a_checkout_is_an_error_naming_it_and_git_s_reason() {
        // The temp directory may itself sit inside a checkout: git must not look above it.
        let plain = tempfile::tempdir().unwrap();
        let ceiling = plain.path().parent().unwrap().canonicalize().unwrap();
        let outside = |dir: &Path| {
            let mut cmd = hermetic(dir);
            // Ask git for German on top of `hermetic`: only the `LC_ALL=C` it sets keeps the
            // message English. The pin bites only where git's German catalog and the
            // `en_US.UTF-8` locale are installed; elsewhere git falls back to English.
            cmd.env("GIT_CEILING_DIRECTORIES", &ceiling)
                .env("LANGUAGE", "de")
                .env("LANG", "en_US.UTF-8");
            cmd
        };
        let msg = load_docs_with(plain.path(), &outside)
            .unwrap_err()
            .to_string();
        let shown = plain.path().display();
        assert!(
            msg.starts_with(&format!(
                "cannot determine the git top level of `{shown}`: "
            )),
            "{msg}"
        );
        assert!(msg.contains("not a git repository"), "{msg}");
    }

    #[test]
    fn a_missing_git_is_an_error_naming_what_was_attempted() {
        let dir = checkout();
        let no_git = |_: &Path| Command::new("codescout-no-such-git-binary");
        let msg = load_docs_with(dir.path(), &no_git).unwrap_err().to_string();
        assert!(
            msg.starts_with("cannot determine the git top level of `"),
            "{msg}"
        );
        assert!(msg.contains("cannot run `git`"), "{msg}");
    }

    #[test]
    fn the_git_builder_removes_the_variables_that_change_what_git_lists_or_where_it_looks() {
        let cmd = git(Path::new("."));
        for var in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_LITERAL_PATHSPECS",
            "GIT_NOGLOB_PATHSPECS",
            "GIT_GLOB_PATHSPECS",
        ] {
            let entry = cmd
                .get_envs()
                .find(|(k, _)| *k == std::ffi::OsStr::new(var));
            assert_eq!(entry, Some((std::ffi::OsStr::new(var), None)), "{var}");
        }
    }

    /// `git` for a control: the scan's command without any `env_remove`, with the machine's git
    /// configuration shut out like [`hermetic`]. A variable the test process inherits reaches it.
    #[cfg(unix)]
    fn bare(dir: &Path) -> Command {
        let mut cmd = Command::new("git");
        cmd.arg("-C")
            .arg(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("XDG_CONFIG_HOME", dir)
            .env("LC_ALL", "C");
        cmd
    }

    /// A pathspec variable changes how git reads the pathspec `list_paths` passes, so with one
    /// exported the listing loses files without an error. The subject is the process environment,
    /// so each case runs in a child process whose environment carries the variable
    /// (`platform::test_child`, `docs/conventions/test-env-isolation.md`). One child per variable:
    /// a child runs a single body.
    #[cfg(unix)]
    fn a_pathspec_variable_does_not_change_the_listing(name: &str, var: &str) {
        crate::platform::test_child::run(module_path!(), name, &[(var, Some("1"))], || {
            let dir = checkout();
            for rel in ["a.md", "B.MD", "sub/s.md", "docs/trackers/t.md"] {
                write(dir.path(), rel, "# x\n");
            }
            let all = ["B.MD", "a.md", "docs/trackers/t.md", "sub/s.md"];

            // Control: the same listing through a git that keeps the variable loses files, so
            // the variable matters in this environment.
            let kept = list_paths(dir.path(), &bare).unwrap();
            assert!(
                kept.len() < all.len(),
                "{var}=1 left the listing whole: {kept:?}"
            );

            let paths = list_checkout_paths_with(dir.path(), &hermetic).unwrap();
            assert_eq!(paths, all, "{var}=1 changed what the scan lists");
        });
    }

    #[cfg(unix)]
    #[test]
    fn exported_literal_pathspecs_do_not_change_the_scan() {
        a_pathspec_variable_does_not_change_the_listing(
            "exported_literal_pathspecs_do_not_change_the_scan",
            "GIT_LITERAL_PATHSPECS",
        );
    }

    #[cfg(unix)]
    #[test]
    fn exported_noglob_pathspecs_do_not_change_the_scan() {
        a_pathspec_variable_does_not_change_the_listing(
            "exported_noglob_pathspecs_do_not_change_the_scan",
            "GIT_NOGLOB_PATHSPECS",
        );
    }

    #[cfg(unix)]
    #[test]
    fn exported_glob_pathspecs_do_not_change_the_scan() {
        a_pathspec_variable_does_not_change_the_listing(
            "exported_glob_pathspecs_do_not_change_the_scan",
            "GIT_GLOB_PATHSPECS",
        );
    }

    /// `GIT_COMMON_DIR` set to another repository makes `ls-files --exclude-standard` read that
    /// repository's `info/exclude`, so an untracked file it excludes is not listed. The other
    /// repository is built before the child starts, because the child's environment names it.
    /// The fixtures are built with `GIT_COMMON_DIR` stripped by the test itself, not by `git`, so
    /// the builder under test is not what makes the setup work.
    #[cfg(unix)]
    #[test]
    fn exported_common_dir_does_not_change_the_scan() {
        let setup = |dir: &Path, args: &[&str]| {
            let out = hermetic(dir)
                .env_remove("GIT_COMMON_DIR")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "init.defaultBranch=main",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        // Built in the parent and, harmlessly, again in the child: the child ignores `envs`, and
        // reads the variable the parent set.
        let other = tempfile::tempdir().unwrap();
        setup(other.path(), &["init", "-q"]);
        write(other.path(), ".git/info/exclude", "*.md\n");
        let common = other.path().join(".git");
        crate::platform::test_child::run(
            module_path!(),
            "exported_common_dir_does_not_change_the_scan",
            &[("GIT_COMMON_DIR", common.to_str())],
            || {
                let dir = tempfile::tempdir().unwrap();
                setup(dir.path(), &["init", "-q"]);
                for rel in ["a.md", "docs/trackers/t.md", "u.md"] {
                    write(dir.path(), rel, "# x\n");
                }
                setup(dir.path(), &["add", "a.md", "docs/trackers/t.md"]);
                setup(dir.path(), &["commit", "-q", "-m", "one"]);

                // Control: through a git that keeps the variable, the untracked `u.md` is not
                // listed and the tracked files stay listed, so the variable matters here.
                let kept = list_paths(dir.path(), &bare).unwrap();
                assert_eq!(
                    kept,
                    ["a.md", "docs/trackers/t.md"],
                    "GIT_COMMON_DIR left u.md listed, or dropped a tracked file"
                );

                let paths = list_checkout_paths_with(dir.path(), &hermetic).unwrap();
                assert_eq!(
                    paths,
                    ["a.md", "docs/trackers/t.md", "u.md"],
                    "GIT_COMMON_DIR changed what the scan lists"
                );
            },
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_checkout_reached_through_a_symlink_is_its_own_top_level() {
        let dir = checkout();
        write(dir.path(), "kept.md", "# kept\n");
        let holder = tempfile::tempdir().unwrap();
        let link = holder.path().join("link");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();
        let loaded = load(&link).unwrap();
        assert_eq!(rel_paths(&loaded), ["kept.md"]);
    }

    #[test]
    fn the_public_entry_points_scan_a_checkout() {
        // Production `git`, not the hermetic builder: one plain fixture, no signing, no ignores.
        let dir = checkout();
        write(dir.path(), "kept.md", "# kept\n");
        let loaded = load_docs(dir.path()).unwrap();
        assert_eq!(rel_paths(&loaded), ["kept.md"]);
        let report =
            lifecycle_findings(dir.path(), d("2026-11-11"), &CheckPolicy::default()).unwrap();
        assert!(report.findings.is_empty() && report.skipped.is_empty());
    }

    #[test]
    fn the_report_serializes_to_this_exact_json() {
        let report = LifecycleReport {
            findings: vec![Finding::RevisitDue {
                entry: k("2026-10-01-waits"),
                revisit_by: d("2026-11-01"),
            }],
            skipped: vec![SkippedDoc {
                rel_path: "gone.md".into(),
                reason: "not on disk".into(),
            }],
        };
        assert_eq!(
            serde_json::to_string(&report).unwrap(),
            concat!(
                r#"{"findings":[{"check":"revisit_due","entry":"2026-10-01-waits","revisit_by":"2026-11-01"}],"#,
                r#""skipped":[{"rel_path":"gone.md","reason":"not on disk"}]}"#
            )
        );
    }

    #[test]
    fn the_report_carries_the_skipped_files_and_obeys_the_policy_it_is_given() {
        let dir = checkout();
        let closed_entry = "docs/boxes/l/l/2026-10-01-fixed-recently.md";
        write(dir.path(), LEDGER_README, LEDGER);
        // Closed on 2026-11-05: six days before `today`.
        write(
            dir.path(),
            closed_entry,
            &entry("fixed", "closed: 2026-11-05\n", ""),
        );
        write(dir.path(), "gone.md", "# gone\n");
        run_git(dir.path(), &["add", "gone.md"]);
        std::fs::remove_file(dir.path().join("gone.md")).unwrap();
        let today = d("2026-11-11");
        let late = Finding::TerminalInLiveDir {
            entry: k("2026-10-01-fixed-recently"),
            closed: d("2026-11-05"),
        };

        // The default grace is 30 days: six days is not late.
        let default = findings(dir.path(), today, &CheckPolicy::default()).unwrap();
        assert!(!default.findings.contains(&late), "{:?}", default.findings);

        // A grace of 0 days makes the same entry late; the scan is the same one.
        let strict = CheckPolicy {
            terminal_grace_days: 0,
        };
        let report = findings(dir.path(), today, &strict).unwrap();
        assert!(report.findings.contains(&late), "{:?}", report.findings);

        // Both reports say what the scan could not read.
        let gone = [SkippedDoc {
            rel_path: "gone.md".into(),
            reason: "not on disk".into(),
        }];
        assert_eq!(default.skipped, gone);
        assert_eq!(report.skipped, gone);
    }

    #[test]
    fn findings_over_a_small_repo_match_the_pure_check() {
        let dir = checkout();
        let files = [
            (LEDGER_README, LEDGER.to_string()),
            (CITER, cites_a_fixed_bug()),
            (
                "docs/boxes/l/l/2026-10-01-waits.md",
                entry("waiting", "revisit_by: 2026-11-01\n", ""),
            ),
            (
                "docs/boxes/l/l/2026-10-01-fixed-long-ago.md",
                entry("fixed", "closed: 2026-10-02\n", ""),
            ),
            // A non-Markdown file is never read: the tree gets empty text for it.
            ("docs/boxes/l/l/notes.txt", String::new()),
            ("docs/issues/2026-10-05-the-bug.md", BUG.to_string()),
        ];
        for (rel, text) in &files {
            write(dir.path(), rel, text);
        }
        write(dir.path(), "docs/boxes/l/l/notes.txt", "scratch\n");
        let today = d("2026-11-11");
        let policy = CheckPolicy::default();

        let tree = LifecycleTree::build(files.iter().map(|(rel, text)| doc(rel, text)));
        let expected = check(&tree, today, &policy);
        assert!(
            expected.len() >= 3,
            "the fixture must produce findings: {expected:?}"
        );

        let report = findings(dir.path(), today, &policy).unwrap();
        assert_eq!(report.findings, expected);
        assert!(report.skipped.is_empty());
    }
}
