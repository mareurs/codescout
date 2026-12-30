//! The skeleton step: the first box write of a repository, a key-less `codescout box add` or a
//! `codescout box new`, makes the root index (`.codescout/harness.md`) and the root ledger
//! (`runtime/runtime`) when they are missing, and says so in lines that follow its answer. A read, the
//! bare `codescout box` included, makes neither.
//!
//! `add` files in the root ledger, so its step runs before the entry is filed ([`before_first_add`]),
//! after every check that can refuse the call. `box new`, and an `add` that lacks only the index, run
//! the step after they succeed ([`after_a_write`]): a refused call leaves nothing written.

use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::guard::BranchGuard;
use super::new::{
    commit_commands, is_at_root, make_box, on_one_line, quoted_root, Made, Refusal, KEY_SPACE_HINT,
    ROOT_LEDGER_NAME,
};
use super::open::{git, root_ledger_is_missing, ROOT_INDEX};
use super::write::Refusal as WriteRefusal;
use super::BoxArgs;
use crate::cli::hot_view::Outcome;
use crate::librarian::lifecycle::schema::{parse_schema, CollectionSchema};
use crate::markdown::frontmatter::Frontmatter;
use crate::util::path_security::{is_linked_worktree, worktree_main_root};

/// The text of a new root index. Short and generic: the long reference is in the card
/// (`codescout box help`).
const INDEX_TEXT: &str = include_str!("skeleton/root-index.md");

/// The message of the commit that the lines propose.
const COMMIT_MESSAGE: &str = "docs: the box skeleton";

/// Whether the call is the root view: no key, no verb, no `--help`, and not `--json`.
/// It writes no skeleton; the promote step of `scratch.rs` runs on it, and on no other call.
pub(super) fn is_bare_view(args: &BoxArgs) -> bool {
    args.key.is_none() && args.verb.is_none() && !args.help && !super::wants_json(args)
}

/// Write the index into `root`. `Ok(true)` when this call made it, `Ok(false)` when a file (or a
/// link, or a folder) is already there, whatever its bytes: an existing index is never touched.
fn make_index(root: &Path) -> std::io::Result<bool> {
    let path = root.join(ROOT_INDEX);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    if let Err(e) = file.write_all(INDEX_TEXT.as_bytes()) {
        // Do not leave half an index that the next call would take for a made one.
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(true)
}

/// One line for each of `paths` (relative to `root`) that git ignores: the path and the way out.
/// A path in a folder that is ignored itself cannot be un-ignored by a `!/<path>` line, so its line
/// gives `git add -f`; any other gives the line to add to `.gitignore`. The step adds no such line: what
/// the repository ignores of its own is the user's choice. The lines it does add are `.hidden/` and the
/// opt-in to the derived index, with the first collection ([`make_box`], through
/// [`super::files::gitignore_lines`]).
fn ignored_lines(root: &Path, paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter(|p| is_ignored(root, p))
        .map(|p| {
            let shown = quoted_root(Path::new(p));
            // Git cannot re-include a file under an ignored folder: `!/<path>` has no effect there.
            if under_ignored_folder(root, p) {
                format!(
                    "skeleton: {shown} is ignored; git cannot re-include it under an ignored folder; commit it with git add -f -- {shown}"
                )
            } else {
                format!("skeleton: .gitignore ignores {shown}; add the line !/{p}")
            }
        })
        .collect()
}

/// Whether git ignores `path` (relative to `root`).
pub(super) fn is_ignored(root: &Path, path: &str) -> bool {
    git(root, &["check-ignore", "-q", "--", path]).is_some()
}

/// Whether the folder that holds `path` (relative to `root`) is ignored itself.
fn under_ignored_folder(root: &Path, path: &str) -> bool {
    let parent = Path::new(path).parent().and_then(Path::to_str);
    parent.is_some_and(|d| !d.is_empty() && is_ignored(root, d))
}

/// `add` is the line of [`commit_commands`] (`git add <paths>` or `git -C <root> add <paths>`): the
/// same line with `-f`, which a path under an ignored folder needs. A plain `git add` of such a
/// path exits 1 ("paths are ignored") and stages nothing.
pub(super) fn forced_add(add: &str, from_root: bool, root: &Path) -> String {
    let git = if from_root {
        "git".to_string()
    } else {
        format!("git -C {}", quoted_root(root))
    };
    match add.strip_prefix(&format!("{git} add ")) {
        Some(paths) => format!("{git} add -f {paths}"),
        None => add.to_string(),
    }
}

/// What the answer says before the reason that a make gave for a root ledger it did not write.
pub(super) const LEDGER_NOT_MADE: &str = "the root ledger was not made";

/// What the step did: the lines for the answer (what it made and how to commit it), the files it
/// made, and why the root ledger was not made (`None` when it was, or when it was there), which the
/// caller says.
#[derive(Debug, Default)]
pub(super) struct Step {
    pub(super) lines: Vec<String>,
    pub(super) files: Vec<String>,
    pub(super) ledger_refused: Option<String>,
}

/// Whether the call is a key-less `add`, which files in the root ledger.
fn is_root_add(args: &BoxArgs) -> bool {
    args.root_form && args.verb.as_deref() == Some("add") && !super::asks_for_help(args)
}

/// Whether the call is an `add` that must make the root ledger it files in. An `add` that the key of
/// a live box stands in the way of is left to [`super::root::refusal`].
pub(super) fn makes_the_ledger(args: &BoxArgs, root: &Path) -> bool {
    is_root_add(args) && !super::names::names_a_box(root, "add") && root_ledger_is_missing(root)
}

/// The command that files the first entry of a repository with no root ledger, and makes the ledger.
/// In a linked worktree the first `add` makes nothing, so the command is for the main checkout.
fn add_command(root: &Path) -> String {
    let project = is_linked_worktree(root)
        .then(|| worktree_main_root(root))
        .flatten()
        .map(|main| format!(" --project {}", quoted_root(&main)))
        .unwrap_or_default();
    format!("codescout box{project} add --kind note --title \"<title>\" --text body -")
}

/// The command that makes the root ledger in the checkout it runs in, a linked worktree too.
const MAKE_THE_LEDGER: &str = "codescout box new runtime --title Runtime";

/// What a view says after "no root ledger": the write that ends it. A linked worktree is sent to its
/// main checkout, or makes its own ledger when the repository is bare and has none.
pub(super) fn first_write(root: &Path) -> String {
    let add = add_command(root);
    if !is_linked_worktree(root) {
        return format!("the first write makes the root ledger: {add}, or codescout box new <template> <box>/<collection> --title \"<title>\"");
    }
    match worktree_main_root(root) {
        Some(_) => format!("add in the main checkout: {add}"),
        None => format!("make it with: {MAKE_THE_LEDGER}"),
    }
}

/// The refusal of a first `add` in a checkout where the step may not write, before anything is read
/// or written: a linked worktree, whose main checkout holds the skeleton of the repository, or a
/// repository git cannot read. One that has not opted in to the derived index is not refused: the make
/// of the ledger adds the line ([`super::files::add_opt_in`]).
fn checkout_refusal(root: &Path) -> Option<String> {
    if is_linked_worktree(root) {
        return Some(match worktree_main_root(root) {
            Some(_) => format!(
                "this linked worktree has no root ledger, and an add makes none here; add in the main checkout: {}",
                add_command(root)
            ),
            None => format!(
                "this linked worktree has no root ledger, and an add makes none here; make it with: {MAKE_THE_LEDGER}"
            ),
        });
    }
    crate::librarian::derived::guard::opted_in(root)
        .err()
        .map(|e| on_one_line(&format!("{e:#}")))
}

/// The schema of the root ledger that the make will write: the template `runtime` of the repository,
/// else the built-in one. `None` when it does not read; the make then says why.
fn ledger_schema(root: &Path) -> Option<CollectionSchema> {
    let template = super::templates::load(root)
        .templates
        .into_iter()
        .find(|t| t.name == ROOT_LEDGER_NAME)?;
    parse_schema(&Frontmatter {
        title: Some("Runtime".to_string()),
        extra: template.extra,
        ..Default::default()
    })
    .ok()
}

/// The skeleton of a first `add` ([`makes_the_ledger`]), made before its entry is filed: `words` are
/// the arguments after the verb, without `--json`, and `stdin` is what the call reads. `Err` is a
/// refusal that wrote nothing. The checks come first (the checkout, then the entry against the schema
/// the ledger will have), so an `add` that would be refused makes no ledger. A ledger that the make
/// itself could not write is in [`Step::ledger_refused`].
pub(super) async fn before_first_add(
    args: &BoxArgs,
    root: &Path,
    cwd: &Path,
    words: &[String],
    stdin: &mut dyn Read,
) -> Result<Step, WriteRefusal> {
    if let Some(reason) = checkout_refusal(root) {
        return Err(WriteRefusal::new(reason));
    }
    if let Some(schema) = ledger_schema(root) {
        if let Some(refused) = super::write::first_add_refusal(root, words, &schema, stdin) {
            return Err(refused);
        }
    }
    Ok(ensure(args, cwd).await)
}

/// The skeleton step of a call that ended with `code`: a `box new` or a key-less `add` that
/// succeeded makes what is still missing. Empty for every other call. A refused ledger is one of its
/// lines.
pub(super) async fn after_a_write(args: &BoxArgs, cwd: &Path, code: i32) -> Step {
    if code != 0 || !(super::is_make(args) || is_root_add(args)) {
        return Step::default();
    }
    let mut step = ensure(args, cwd).await;
    let refused = step.ledger_refused.take();
    step.lines
        .extend(refused.map(|why| format!("skeleton: {LEDGER_NOT_MADE}: {why}")));
    step
}

/// Put the step in the answer of the write: its lines end the answer, or are the array `skeleton` of
/// the object of `--json`, where `skeleton_files` names the files it made (a script commits or
/// removes them, and does not read them out of a line).
pub(super) fn attach(out: &mut Outcome, step: &Step, json: bool) {
    let lines = &step.lines;
    if lines.is_empty() {
        return;
    }
    if json {
        if let Ok(serde_json::Value::Object(mut map)) = serde_json::from_str(&out.stdout) {
            map.insert("skeleton".into(), serde_json::json!(lines));
            if !step.files.is_empty() {
                map.insert("skeleton_files".into(), serde_json::json!(step.files));
            }
            out.stdout = format!("{}\n", serde_json::Value::Object(map));
            return;
        }
    }
    if !out.stdout.is_empty() && !out.stdout.ends_with('\n') {
        out.stdout.push('\n');
    }
    for line in lines {
        out.stdout.push_str(line);
        out.stdout.push('\n');
    }
}

/// Make what the root box lacks. Nothing when nothing is missing, or when the repository cannot be
/// resolved (the call itself says why). A linked worktree gets nothing: one line names the call to
/// make in the main checkout when neither checkout has the root ledger, and no line otherwise (the
/// next write in the main checkout makes a missing index).
async fn ensure(args: &BoxArgs, cwd: &Path) -> Step {
    ensure_with(args, cwd, |a, c| async move { make_box(&a, &c).await }).await
}

/// [`ensure`] with the make of the ledger given: a test passes a fake, because the real make goes
/// through the `doc` door into the shared catalog.
async fn ensure_with<F, Fut>(args: &BoxArgs, cwd: &Path, make: F) -> Step
where
    F: FnOnce(BoxArgs, PathBuf) -> Fut,
    Fut: std::future::Future<Output = Result<Made, Refusal>>,
{
    ensure_waiting(args, cwd, make, LEDGER_WAIT).await
}

/// How long a call whose make was refused by the write lock waits for the other call to end its
/// ledger. A time bound that only lets a step finish: nothing is shortened by it.
// cap-class: NOT_A_CAP — a wait for another call; no listing or result is shortened
const LEDGER_WAIT: Duration = Duration::from_secs(10);

/// Whether `reason` is one of the four texts that `agent::write_guard` gives for a write it would
/// not wait for any longer: another call holds the project's write lock.
fn is_write_lock_refusal(reason: &str) -> bool {
    [
        "timed out waiting for in-process write lock",
        "timed out before checking cross-process write lock",
        "write lock held by ",
        "another codescout instance is writing to this project",
    ]
    .iter()
    .any(|prefix| reason.starts_with(prefix))
}

/// Whether the root ledger exists now or appears within `budget`: the other call of two at once is
/// making it, and its write lock is what refused this call's make.
async fn ledger_appears_within(root: &Path, budget: Duration) -> bool {
    let deadline = std::time::Instant::now() + budget;
    loop {
        if !root_ledger_is_missing(root) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// [`ensure_with`] with the time to wait for the other call given: a test passes a short one.
///
/// The ledger is made first and the index only beside a ledger that is there, so a make that fails
/// leaves no index behind.
async fn ensure_waiting<F, Fut>(args: &BoxArgs, cwd: &Path, make: F, wait: Duration) -> Step
where
    F: FnOnce(BoxArgs, PathBuf) -> Fut,
    Fut: std::future::Future<Output = Result<Made, Refusal>>,
{
    let mut step = Step::default();
    let Ok(root) = super::project_root(args, cwd) else {
        return step;
    };
    let index_missing = !root.join(ROOT_INDEX).exists();
    let ledger_missing = root_ledger_is_missing(&root);
    if !index_missing && !ledger_missing {
        return step;
    }
    if is_linked_worktree(&root) {
        let main = worktree_main_root(&root);
        if ledger_missing && main.as_deref().is_none_or(root_ledger_is_missing) {
            step.lines.push(match main {
                Some(main) => format!(
                    "skeleton: this is a linked worktree, where the skeleton step makes nothing; make the missing parts with: codescout box --project {} new {ROOT_LEDGER_NAME} --title Runtime",
                    quoted_root(&main)
                ),
                None => format!(
                    "skeleton: this is a linked worktree, where the skeleton step makes nothing; make the root ledger with: {MAKE_THE_LEDGER}"
                ),
            });
        }
        return step;
    }
    let guard = BranchGuard::new(&root);
    guard.before_write();
    let mut made: Vec<String> = Vec::new();
    let mut also_commit: Vec<String> = Vec::new();
    let mut gitignore_notes: Vec<String> = Vec::new();
    if ledger_missing {
        let ledger = BoxArgs {
            key: Some("new".to_string()),
            verb: Some(ROOT_LEDGER_NAME.to_string()),
            args: vec!["--title".to_string(), "Runtime".to_string()],
            project: args.project.clone(),
            json: false,
            help: false,
            root_form: false,
        };
        match make(ledger, cwd.to_path_buf()).await {
            Ok(m) => {
                // The box readme first, when the make wrote one: the ledger is a collection of it.
                made.extend(m.made_box.map(|(box_rel, _)| box_rel));
                made.push(m.rel_path);
                made.extend(m.written);
                // Committed with the rest, but not written by this step: not said as made.
                also_commit = m.also_commit;
                // The lines added to `.gitignore` are in the commit: say why. The other notes of
                // the make are not forwarded.
                gitignore_notes = m.gitignore_note.into_iter().collect();
            }
            Err(refusal) => {
                // Two calls at once: the other one made it, or holds the write lock while it makes
                // it, and that lock is what refused this make. Wait for the ledger before saying
                // that none was made.
                let there = !root_ledger_is_missing(&root)
                    || (is_write_lock_refusal(&refusal.reason)
                        && ledger_appears_within(&root, wait).await);
                if !there {
                    let mut why = on_one_line(&refusal.reason);
                    // The remedy that `box new` prints under its refusal.
                    if refusal.key_space_hint {
                        why.push_str("; ");
                        why.push_str(KEY_SPACE_HINT);
                    }
                    step.ledger_refused = Some(why);
                }
                // What this make wrote before its refusal (the box readme) is this call's to commit.
                made.extend(refusal.wrote);
            }
        }
    }
    if super::is_make(args) {
        // The make that this step follows has put `.gitignore` in its own commit line, with the note.
        also_commit.retain(|rel| rel != ".gitignore");
        gitignore_notes.clear();
    } else if step.ledger_refused.is_some()
        && !made.is_empty()
        && crate::librarian::derived::guard::opt_in_is_uncommitted(&root)
    {
        // The box readme that a failed make left needs the opt-in line.
        also_commit.push(".gitignore".to_string());
    }
    let mut failed = None;
    if index_missing && step.ledger_refused.is_none() {
        match make_index(&root) {
            // The index is said first: it is the entry point.
            Ok(true) => made.insert(0, ROOT_INDEX.to_string()),
            Ok(false) => {}
            Err(e) => {
                failed = Some(format!(
                    "skeleton: the index {ROOT_INDEX} was not made: {}",
                    on_one_line(&e.to_string())
                ))
            }
        }
    }
    if !made.is_empty() {
        let paths: Vec<&str> = made
            .iter()
            .chain(&also_commit)
            .map(String::as_str)
            .collect();
        let from_root = is_at_root(&root, cwd);
        let (mut add, commit) = commit_commands(&root, from_root, &paths, COMMIT_MESSAGE);
        if paths.iter().any(|p| under_ignored_folder(&root, p)) {
            add = forced_add(&add, from_root, &root);
        }
        // The ignored-path lines come before the add and the commit: those fail until the way out
        // of the ignore is taken.
        step.lines
            .push(format!("skeleton: made {}", made.join(", ")));
        step.lines.extend(ignored_lines(&root, &made));
        step.lines
            .extend(gitignore_notes.iter().map(|n| format!("skeleton: {n}")));
        guard.wrote(&made);
        for rel in &also_commit {
            guard.carries(rel);
        }
        match guard.refusal() {
            Some(why) => {
                let why = format!("no commit line: {why}");
                step.lines
                    .extend(why.lines().map(|l| format!("skeleton: {l}")));
            }
            None => {
                step.lines.push(format!("skeleton: {add}"));
                step.lines.push(format!("skeleton: {commit}"));
            }
        }
    }
    step.lines.extend(failed);
    step.files = made;
    step
}

#[cfg(test)]
mod tests {
    use super::super::commit::tests::{repo_with_readme, T};
    use super::*;
    use crate::librarian::lifecycle::schema::StatusClass;

    fn args(key: Option<&str>, verb: Option<&str>, help: bool) -> BoxArgs {
        BoxArgs {
            key: key.map(String::from),
            verb: verb.map(String::from),
            args: Vec::new(),
            project: None,
            json: false,
            help,
            root_form: false,
        }
    }

    /// A key-less `add`, as `moved` hands it to the dispatch.
    fn first_add() -> BoxArgs {
        super::super::root::root_form(args(Some("add"), None, false))
    }

    /// An empty git repository: `.git` and nothing else.
    fn empty_repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let out = std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(d.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success());
        d
    }

    #[test]
    fn only_the_root_view_is_a_bare_view() {
        assert!(is_bare_view(&args(None, None, false)));
        assert!(!is_bare_view(&args(Some("frictions"), None, false)));
        assert!(!is_bare_view(&args(None, Some("add"), false)));
        assert!(!is_bare_view(&args(None, None, true)));
        assert!(!is_bare_view(&args(Some("new"), None, false)));
        assert!(!is_bare_view(&args(Some("new"), Some("runtime"), false)));
    }

    #[test]
    fn the_index_text_is_short_and_teaches_the_two_entry_points() {
        assert!(INDEX_TEXT.len() <= 2200, "{} bytes", INDEX_TEXT.len());
        assert!(INDEX_TEXT.contains("codescout box help"));
        assert!(INDEX_TEXT.contains("codescout box new"));
        assert!(!INDEX_TEXT.contains("src/"));
        assert!(!INDEX_TEXT.contains("tests/test_"));
    }

    #[test]
    fn the_index_text_teaches_the_scripts_index() {
        assert!(INDEX_TEXT.contains("scripts/index.md"));
    }

    /// The root view prints the first paragraph clipped at 600 bytes: the teaching must fit whole.
    #[test]
    fn the_first_paragraph_of_the_index_text_fits_the_root_view_whole() {
        let first = INDEX_TEXT.split("\n\n").nth(1).unwrap();
        assert!(first.len() <= 600, "{} bytes: {first}", first.len());
        assert!(first.contains("`codescout box`"));
        assert!(first.contains("runtime"));
    }

    #[test]
    fn make_index_writes_the_text_into_an_empty_repository() {
        let d = empty_repo();
        assert!(make_index(d.path()).unwrap());
        let text = std::fs::read_to_string(d.path().join(ROOT_INDEX)).unwrap();
        assert_eq!(text, INDEX_TEXT);
    }

    #[test]
    fn make_index_leaves_an_existing_file_of_any_bytes_alone() {
        for bytes in [&b"my own index\n"[..], &b""[..], &[0xff, 0xfe, 0x00][..]] {
            let d = empty_repo();
            let path = d.path().join(ROOT_INDEX);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            assert!(!make_index(d.path()).unwrap(), "{bytes:?}");
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn ignored_lines_name_what_git_ignores_and_nothing_else() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(".gitignore", "/.codescout/*\n");
        let root = t.repo.path();
        let lines = ignored_lines(
            root,
            &[
                ".codescout/harness.md".to_string(),
                "docs/boxes/runtime/runtime/readme.md".to_string(),
            ],
        );
        assert_eq!(
            lines,
            [
                "skeleton: .gitignore ignores .codescout/harness.md; add the line !/.codescout/harness.md"
            ]
        );
        assert!(ignored_lines(root, &["docs/a.md".to_string()]).is_empty());
    }

    /// Git cannot re-include a file under an ignored folder: the line gives `git add -f`.
    #[test]
    fn ignored_lines_under_an_ignored_folder_say_add_dash_f() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(".gitignore", ".codescout/\n");
        t.write(ROOT_INDEX, "x\n");
        let lines = ignored_lines(t.repo.path(), &[ROOT_INDEX.to_string()]);
        assert_eq!(
            lines,
            [
                "skeleton: .codescout/harness.md is ignored; git cannot re-include it under an ignored folder; commit it with git add -f -- .codescout/harness.md"
            ]
        );
    }

    /// A repository whose root ledger exists, so that the step makes the index only: the make of a
    /// ledger goes through the `doc` door and the shared catalog, which a unit test must not reach.
    fn repo_with_a_ledger() -> T {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(
            "docs/boxes/runtime/runtime/readme.md",
            "---\ntitle: Runtime\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nThe root ledger.\n",
        );
        t
    }

    #[tokio::test]
    async fn ensure_makes_the_index_says_so_and_a_second_call_is_silent() {
        let t = repo_with_a_ledger();
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&first_add(), &cwd).await.lines;
        assert_eq!(
            lines,
            [
                "skeleton: made .codescout/harness.md",
                "skeleton: git add .codescout/harness.md",
                "skeleton: git commit -m \"docs: the box skeleton\" -- .codescout/harness.md",
            ]
        );
        assert_eq!(
            std::fs::read_to_string(cwd.join(ROOT_INDEX)).unwrap(),
            INDEX_TEXT
        );
        assert!(ensure(&first_add(), &cwd).await.lines.is_empty());
    }

    #[tokio::test]
    async fn ensure_from_a_subfolder_prints_git_dash_c() {
        let t = repo_with_a_ledger();
        let root = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&first_add(), &root.join("docs")).await.lines;
        let git = format!("git -C {}", quoted_root(&root));
        assert_eq!(
            lines[1],
            format!("skeleton: {git} add .codescout/harness.md")
        );
        assert_eq!(
            lines[2],
            format!(
                "skeleton: {git} commit -m \"docs: the box skeleton\" -- .codescout/harness.md"
            )
        );
    }

    #[tokio::test]
    async fn ensure_leaves_an_existing_index_alone_and_says_nothing() {
        let t = repo_with_a_ledger();
        t.write(ROOT_INDEX, "mine\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        assert!(ensure(&first_add(), &cwd).await.lines.is_empty());
        assert_eq!(
            std::fs::read_to_string(cwd.join(ROOT_INDEX)).unwrap(),
            "mine\n"
        );
    }

    /// A made ledger for the fakes: the readme of the root ledger is written, as the make writes it.
    fn write_ledger(root: &Path) {
        let dir = root.join("docs/boxes/runtime/runtime");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("readme.md"),
            "---\ntitle: Runtime\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nThe root ledger.\n",
        )
        .unwrap();
    }

    fn made(root: &Path) -> Made {
        Made {
            root: root.to_path_buf(),
            rel_path: "docs/boxes/runtime/runtime/readme.md".to_string(),
            target: "runtime".to_string(),
            address: crate::librarian::lifecycle::address::Address {
                box_key: crate::librarian::identity::key::Key::parse("runtime").unwrap(),
                collection: crate::librarian::lifecycle::address::CollectionPath::single(
                    crate::librarian::identity::key::Key::parse("runtime").unwrap(),
                ),
            },
            made_box: None,
            name: "runtime".to_string(),
            written: Vec::new(),
            verbs: Vec::new(),
            notes: Vec::new(),
            gitignore_note: None,
            also_commit: Vec::new(),
        }
    }

    /// A refusal of the make is one line, and no index is made beside a ledger that is not there: the
    /// call wrote nothing.
    // mutation: make the index before the ledger, or drop `step.ledger_refused.is_none()`.
    #[tokio::test]
    async fn ensure_says_in_one_line_why_the_ledger_was_not_made() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let step = ensure_with(&first_add(), &cwd, |_, _| async {
            Err(Refusal::from("the folder holds\na file"))
        })
        .await;
        assert!(step.lines.is_empty(), "{step:?}");
        assert_eq!(
            step.ledger_refused.as_deref(),
            Some("the folder holds a file")
        );
        assert!(root_ledger_is_missing(&cwd));
        assert!(!cwd.join(ROOT_INDEX).exists());
    }

    /// A refusal that carries the key-space remedy says it too, as `box new` does: the agent that
    /// reads only the lines of the view gets the same sentence.
    // mutation: leave `refusal.key_space_hint` out of the line.
    #[tokio::test]
    async fn ensure_says_the_key_space_remedy_when_the_refusal_carries_it() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let step = ensure_with(&first_add(), &cwd, |_, _| async {
            Err(Refusal {
                reason: "the key of .codescout/box/templates/runtime/readme.md is taken".into(),
                key_space_hint: true,
                wrote: Vec::new(),
            })
        })
        .await;
        assert_eq!(
            step.ledger_refused.expect("a reason"),
            format!(
                "the key of .codescout/box/templates/runtime/readme.md is taken; {}",
                super::super::new::KEY_SPACE_HINT
            )
        );
    }

    /// Two calls at once: the other call made the ledger while this make was refused. No line.
    #[tokio::test]
    async fn ensure_is_silent_when_the_ledger_appeared_while_its_make_was_refused() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(ROOT_INDEX, "mine\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let root = cwd.clone();
        let lines = ensure_with(&first_add(), &cwd, move |_, _| async move {
            write_ledger(&root);
            Err(Refusal::from("the box runtime exists"))
        })
        .await
        .lines;
        assert!(lines.is_empty(), "{lines:?}");
    }

    /// Two calls at once, the slow way round: this make is refused by the write lock that the other
    /// call holds while it makes the ledger, and the ledger shows up a moment later. "Was not made"
    /// would be false by then, so this call waits for the ledger and says nothing.
    // mutation: drop `ledger_appears_within` from the arm of a refusal by the write lock.
    #[tokio::test]
    async fn ensure_waits_for_the_ledger_when_its_make_is_refused_by_the_write_lock() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(ROOT_INDEX, "mine\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let root = cwd.clone();
        let lines = ensure_with(&first_add(), &cwd, move |_, _| async move {
            // The other call ends its ledger a little after this refusal.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                write_ledger(&root);
            });
            Err(Refusal::from(
                "write lock held by codescout-cli call doc.create",
            ))
        })
        .await
        .lines;
        assert!(lines.is_empty(), "{lines:?}");
    }

    /// The holder of the lock is not making the ledger (a long write of another kind): after the
    /// wait the line says what the make said.
    // mutation: print nothing for a refusal by the write lock.
    #[tokio::test]
    async fn ensure_says_the_lock_refusal_when_the_ledger_does_not_appear_in_the_wait() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(ROOT_INDEX, "mine\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let step = ensure_waiting(
            &first_add(),
            &cwd,
            |_, _| async {
                Err(Refusal::from(
                    "write lock held by codescout:sid-a edit_file",
                ))
            },
            Duration::from_millis(150),
        )
        .await;
        assert_eq!(
            step.ledger_refused.as_deref(),
            Some("write lock held by codescout:sid-a edit_file")
        );
    }

    // mutation: look once and return, or return true at once.
    #[tokio::test]
    async fn ledger_appears_within_sees_a_ledger_written_during_the_wait() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let root = std::fs::canonicalize(t.repo.path()).unwrap();
        let writer = root.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            write_ledger(&writer);
        });
        // The budget is a ceiling: the call returns as soon as the ledger is there.
        assert!(ledger_appears_within(&root, Duration::from_secs(60)).await);
    }

    #[tokio::test]
    async fn ledger_appears_within_gives_up_when_no_ledger_is_written() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let root = std::fs::canonicalize(t.repo.path()).unwrap();
        assert!(!ledger_appears_within(&root, Duration::from_millis(120)).await);
    }

    // mutation: widen the test to every refusal, or leave one of the four texts out.
    #[test]
    fn only_the_four_texts_of_the_write_guard_are_lock_refusals() {
        for yes in [
            "write lock held by codescout-cli call doc.create",
            "timed out waiting for in-process write lock",
            "timed out before checking cross-process write lock",
            "another codescout instance is writing to this project",
        ] {
            assert!(is_write_lock_refusal(yes), "{yes}");
        }
        for no in [
            "the folder holds\na file",
            "the box runtime exists",
            "the write lock is a file",
            "",
        ] {
            assert!(!is_write_lock_refusal(no), "{no}");
        }
    }

    /// Two calls at once, in the one order that leaves a file to this call: this make wrote the box
    /// readme first, the other call won the ledger readme, and this make's ledger create was then
    /// refused (`make_box` answers with `wrote` = the box readme). The box readme is in this call's
    /// lines, so some printed commit line names it.
    // mutation: drop `made.extend(refusal.wrote)`; the box readme is then in no printed line.
    #[tokio::test]
    async fn ensure_names_the_box_readme_its_refused_make_wrote_when_the_other_call_made_the_ledger(
    ) {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        t.write(ROOT_INDEX, "mine\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let root = cwd.clone();
        let lines = ensure_with(&first_add(), &cwd, move |_, _| async move {
            // This make's box readme, then the other call's ledger, then this make's refusal.
            std::fs::create_dir_all(root.join("docs/boxes/runtime")).unwrap();
            std::fs::write(
                root.join("docs/boxes/runtime/readme.md"),
                "---\nkind: box\ntitle: Runtime\n---\n# Runtime\n",
            )
            .unwrap();
            write_ledger(&root);
            Err(Refusal {
                reason: "the collection folder docs/boxes/runtime/runtime holds files".into(),
                key_space_hint: false,
                wrote: vec!["docs/boxes/runtime/readme.md".to_string()],
            })
        })
        .await
        .lines;
        assert_eq!(
            lines,
            [
                "skeleton: made docs/boxes/runtime/readme.md",
                "skeleton: git add docs/boxes/runtime/readme.md",
                "skeleton: git commit -m \"docs: the box skeleton\" -- docs/boxes/runtime/readme.md",
            ]
        );
    }

    /// The step hands the make the key `new`, the template `runtime` and the title, and says what the
    /// make made, the ledger paths after the index.
    #[tokio::test]
    async fn ensure_says_what_the_make_of_the_ledger_made() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let root = cwd.clone();
        let lines = ensure_with(&first_add(), &cwd, move |a, _| async move {
            assert_eq!(a.key.as_deref(), Some("new"));
            assert_eq!(a.verb.as_deref(), Some("runtime"));
            assert_eq!(a.args, ["--title", "Runtime"]);
            write_ledger(&root);
            let mut m = made(&root);
            m.made_box = Some((
                "docs/boxes/runtime/readme.md".to_string(),
                "Runtime".to_string(),
            ));
            m.also_commit.push(".codescout/key-space.toml".to_string());
            Ok(m)
        })
        .await
        .lines;
        // `key-space.toml` is committed with the rest, but the step did not write it. The box
        // readme the make wrote comes before the ledger.
        assert_eq!(
            lines[0],
            "skeleton: made .codescout/harness.md, docs/boxes/runtime/readme.md, docs/boxes/runtime/runtime/readme.md"
        );
        assert_eq!(
            lines[1],
            "skeleton: git add .codescout/harness.md docs/boxes/runtime/readme.md docs/boxes/runtime/runtime/readme.md .codescout/key-space.toml"
        );
        assert!(
            lines[2].ends_with("-- .codescout/harness.md docs/boxes/runtime/readme.md docs/boxes/runtime/runtime/readme.md .codescout/key-space.toml"),
            "{lines:?}"
        );
        assert_eq!(lines.len(), 3, "{lines:?}");
    }

    /// The step forwards the make's typed `gitignore_note` and no other note, whatever the other notes
    /// say: a note that names `.hidden/` for another reason is not the `.gitignore` line.
    #[tokio::test]
    async fn ensure_forwards_the_gitignore_note_by_its_field_and_no_other_note() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let root = cwd.clone();
        let lines = ensure_with(&first_add(), &cwd, move |_, _| async move {
            write_ledger(&root);
            let mut m = made(&root);
            m.notes = vec!["not copied, neither a verb nor a test: .hidden/x".to_string()];
            m.gitignore_note = Some("the gitignore line is in the commit".to_string());
            Ok(m)
        })
        .await
        .lines;
        assert!(
            lines.contains(&"skeleton: the gitignore line is in the commit".to_string()),
            "{lines:?}"
        );
        assert!(!lines.iter().any(|l| l.contains("not copied")), "{lines:?}");
    }

    /// Only a `box new` or a key-less `add` that succeeded completes the skeleton.
    // mutation: drop `code != 0`, or drop the test of the call, from `after_a_write`.
    #[tokio::test]
    async fn after_a_write_makes_nothing_for_a_refused_write_or_any_other_call() {
        let t = repo_with_a_ledger();
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        for a in [
            args(None, None, false),
            args(None, None, true),
            args(Some("help"), None, false),
            args(Some("new"), None, false),
            args(Some("frictions"), Some("add"), false),
            super::super::root::root_form(args(Some("check"), None, false)),
            super::super::root::root_form(args(Some("add"), None, true)),
        ] {
            assert!(after_a_write(&a, &cwd, 0).await.lines.is_empty(), "{a:?}");
        }
        for a in [first_add(), args(Some("new"), Some("adr"), false)] {
            for code in [1, 2] {
                assert!(
                    after_a_write(&a, &cwd, code).await.lines.is_empty(),
                    "{a:?}"
                );
            }
        }
        assert!(!cwd.join(ROOT_INDEX).exists());
        for a in [first_add(), args(Some("new"), Some("adr"), false)] {
            let lines = after_a_write(&a, &cwd, 0).await.lines;
            assert_eq!(lines[0], "skeleton: made .codescout/harness.md", "{a:?}");
            std::fs::remove_file(cwd.join(ROOT_INDEX)).unwrap();
        }
    }

    /// A first `add` that the root ledger would refuse is refused before the ledger is made. Each case
    /// is one the ledger refuses once it is there.
    // mutation: drop the call of `first_add_refusal`, or one of its checks.
    #[tokio::test]
    async fn a_first_add_that_the_ledger_would_refuse_writes_nothing() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        for (words, stdin, why) in [
            (&["--kind", "note"][..], "", "no entry was given"),
            (&["--title", "T"], "", "no entry kind was given"),
            (
                &["--title", "T", "--kind", "bug"],
                "",
                "`bug` is no entry kind of the root ledger",
            ),
            (
                &["--title", "T", "--kind", "note", "--status", "wip"],
                "",
                "status \"wip\" is not declared",
            ),
            (
                &["--title", "!!!", "--kind", "note"],
                "",
                "title \"!!!\" is not a one-line title",
            ),
            (
                &["--title", "T", "--kind", "note", "--status", "blocked"],
                "",
                "needs a revisit_by date",
            ),
            (&["-"], "{\"title\":", "stdin"),
            (&["-"], "{\"title\":\"T\",\"kind\":\"note\",\"fields\":{\"valid\":3}}", "extra.valid is not a string"),
            (&["-"], "{\"title\":\"T\",\"kind\":\"note\",\"status\":\"blocked\",\"revisit_by\":\"2099-1-1\"}", "not a YYYY-MM-DD date"),
            (
                &["--title", "T", "--kind", "note", "--status", "proposed"],
                "",
                "status \"proposed\" is not declared",
            ),
            (
                &["--title", "T", "--kind", "memory", "--status", "nope"],
                "",
                "status \"nope\" is not declared",
            ),
            (
                &[
                    "--title",
                    "T",
                    "--kind",
                    "note",
                    "--status",
                    "blocked",
                    "--revisit-by",
                    "soon",
                ],
                "",
                "not a YYYY-MM-DD date",
            ),
            (
                &["-"],
                "{\"title\":\"T\",\"kind\":\"note\",\"status\":\"blocked\",\"revisit_by\":12}",
                "not a YYYY-MM-DD date",
            ),
            (
                &["--title", "T", "--kind", "note", "--anchor", ".gitignore"],
                "",
                "of kind `note`",
            ),
            (
                &["--title", "T", "--kind", "decision", "--anchor", "nope.rs"],
                "",
                "the file does not exist",
            ),
            (
                &["--title", "T", "--kind", "memory", "--anchor", "nope.rs"],
                "",
                "the file does not exist",
            ),
            (
                &["-"],
                "{\"title\":\"T\",\"kind\":\"note\",\"fields\":{\"foo\":\"x\"}}",
                "field \"foo\"",
            ),
            (
                &["--title", "T", "--kind", "note", "--attach", "no-such-file"],
                "",
                "no-such-file",
            ),
        ] {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            let mut input = stdin.as_bytes();
            let refused = before_first_add(&first_add(), &root, &root, &words, &mut input)
                .await
                .expect_err(&format!("{words:?}"));
            assert!(refused.reason.contains(why), "{words:?}: {refused:?}");
        }
        assert!(!root.join(".codescout").exists());
        assert!(!root.join("docs").exists());
    }

    /// The check of a first `add` is not stricter than the ledger: each of these is an entry that the
    /// ledger files (a kind it is taught, a blocked entry with its date, a declared field).
    // mutation: drop the `memory` exception, or leave `revisit_by` among the fields.
    #[test]
    fn the_check_of_a_first_add_passes_what_the_ledger_takes() {
        let d = empty_repo();
        let schema = ledger_schema(d.path()).expect("the built-in template reads");
        for json in [
            r#"{"title":"T","kind":"note"}"#,
            r#"{"title":"T","kind":"note","body":"b","topics":["x"],"tags":["y"]}"#,
            r#"{"title":"T","kind":"memory","body":"b"}"#,
            r#"{"title":"T","kind":"residual","status":"blocked","fields":{"revisit_by":"2099-01-01"}}"#,
            r#"{"title":"T","kind":"residual","status":"blocked","revisit_when":"the release"}"#,
            r#"{"title":"T","kind":"decision","status":"done"}"#,
            r#"{"title":"T","kind":"memory","status":"kept","revisit_by":"2099-01-01"}"#,
            r#"{"title":"T","kind":"memory","body":"b","revisit_by":"2099-01-01"}"#,
        ] {
            let words = [json.to_string()];
            let refused = super::super::write::first_add_refusal(
                d.path(),
                &words,
                &schema,
                &mut std::io::empty(),
            );
            assert_eq!(refused, None, "{json}");
        }
        // A ledger of a repository template that defers a proposal: the add gives it its event.
        let mut schema = schema;
        schema
            .statuses
            .insert("proposed".to_string(), StatusClass::Deferred);
        for (fields, taken) in [("{}", true), (r#"{"revisit_by":null}"#, false)] {
            let words = [format!(
                r#"{{"title":"T","kind":"note","body":"b","status":"proposed","fields":{fields}}}"#
            )];
            let refused = super::super::write::first_add_refusal(
                d.path(),
                &words,
                &schema,
                &mut std::io::empty(),
            );
            assert_eq!(refused.is_none(), taken, "{fields}: {refused:?}");
        }
    }

    /// A checkout that has not opted in is not refused: the make of the ledger adds the line, and the
    /// commit of the skeleton takes `.gitignore` with it.
    // mutation: refuse `Ok(false)` in `checkout_refusal`, or drop `add_opt_in` from `make_box`.
    #[tokio::test]
    async fn a_first_add_opts_the_repository_in_and_commits_the_line() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let root = std::fs::canonicalize(t.repo.path()).unwrap();
        let words = ["--title", "T", "--kind", "note"].map(String::from);
        let step = before_first_add(&first_add(), &root, &root, &words, &mut std::io::empty())
            .await
            .expect("the make opts in");
        assert_eq!(step.ledger_refused, None);
        assert!(!root_ledger_is_missing(&root));
        assert!(std::fs::read_to_string(root.join(".gitignore"))
            .unwrap()
            .lines()
            .any(|l| l == "/.codescout/derived.db*"));
        let note = super::super::files::OptIn::NOTE;
        assert!(step.lines.iter().any(|l| l.contains(note)), "{step:?}");
        assert!(
            step.lines
                .iter()
                .any(|l| l.contains("git add") && l.contains(" .gitignore")),
            "{step:?}"
        );
    }

    #[tokio::test]
    async fn ensure_in_a_linked_worktree_makes_nothing_and_names_the_main_checkout() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let wt = t.repo.path().join("wt");
        t.g(&["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "side"]);
        let cwd = std::fs::canonicalize(&wt).unwrap();
        let lines = ensure(&first_add(), &cwd).await.lines;
        assert_eq!(lines.len(), 1, "{lines:?}");
        let main = std::fs::canonicalize(t.repo.path()).unwrap();
        assert!(
            lines[0].ends_with(&format!(
                "codescout box --project {} new runtime --title Runtime",
                main.display()
            )),
            "{lines:?}"
        );
        assert!(
            lines[0].contains("the skeleton step makes nothing"),
            "{lines:?}"
        );
        assert!(!cwd.join(ROOT_INDEX).exists());
        assert!(root_ledger_is_missing(&cwd));
        assert!(!main.join(ROOT_INDEX).exists());
        // A first `add` there is refused, with the same add for the main checkout.
        let refused = before_first_add(&first_add(), &cwd, &cwd, &[], &mut std::io::empty())
            .await
            .expect_err("a linked worktree");
        assert_eq!(
            refused.reason,
            format!(
                "this linked worktree has no root ledger, and an add makes none here; add in the main checkout: codescout box --project {} add --kind note --title \"<title>\" --text body -",
                main.display()
            )
        );
        assert!(!cwd.join(ROOT_INDEX).exists() && root_ledger_is_missing(&cwd));
    }

    /// The main checkout has both parts: a worktree call has nothing to say and makes nothing.
    #[tokio::test]
    async fn ensure_in_a_linked_worktree_is_silent_when_the_main_checkout_has_the_skeleton() {
        let t = repo_with_a_ledger();
        t.write(ROOT_INDEX, "mine\n");
        let wt = t.repo.path().join("wt");
        t.g(&["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "side"]);
        let cwd = std::fs::canonicalize(&wt).unwrap();
        assert!(ensure(&first_add(), &cwd).await.lines.is_empty());
        assert!(!cwd.join(ROOT_INDEX).exists());
        assert!(root_ledger_is_missing(&cwd));
    }

    /// A made path under an ignored folder needs `git add -f`: the plain add exits 1 and stages
    /// nothing, so the add line itself carries the `-f`.
    #[tokio::test]
    async fn ensure_forces_the_add_line_of_a_path_under_an_ignored_folder() {
        let t = repo_with_a_ledger();
        t.write(".gitignore", ".codescout/\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&first_add(), &cwd).await.lines;
        assert_eq!(
            lines,
            [
                "skeleton: made .codescout/harness.md",
                "skeleton: .codescout/harness.md is ignored; git cannot re-include it under an ignored folder; commit it with git add -f -- .codescout/harness.md",
                "skeleton: git add -f .codescout/harness.md",
                "skeleton: git commit -m \"docs: the box skeleton\" -- .codescout/harness.md",
            ]
        );
    }

    #[test]
    fn forced_add_keeps_the_git_c_prefix_and_the_paths() {
        let root = Path::new("/r");
        assert_eq!(
            forced_add("git add a b", true, root),
            "git add -f a b".to_string()
        );
        let (add, _) = commit_commands(root, false, &["a", "b"], "m");
        assert_eq!(
            forced_add(&add, false, root),
            add.replacen(" add ", " add -f ", 1)
        );
        assert_eq!(forced_add("something else", true, root), "something else");
    }

    /// The main checkout has one of the two parts only: the worktree call speaks when the ledger is the
    /// missing part, and is silent for the index, which the next write in the main checkout makes.
    #[tokio::test]
    async fn ensure_in_a_linked_worktree_speaks_when_the_main_checkout_lacks_the_ledger() {
        for index_only in [true, false] {
            let t = if index_only {
                let t = repo_with_readme("---\ntitle: L\n---\n");
                t.write(ROOT_INDEX, "mine\n");
                t
            } else {
                repo_with_a_ledger()
            };
            let wt = t.repo.path().join("wt");
            t.g(&["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "side"]);
            let cwd = std::fs::canonicalize(&wt).unwrap();
            let lines = ensure(&first_add(), &cwd).await.lines;
            assert_eq!(
                lines.len(),
                usize::from(index_only),
                "index_only={index_only}: {lines:?}"
            );
        }
    }

    #[test]
    fn attach_puts_the_lines_last_in_text_and_in_the_object_of_json() {
        let out = |stdout: &str| Outcome {
            code: 0,
            stdout: stdout.to_string(),
        };
        let step = Step {
            lines: vec!["skeleton: made a".to_string()],
            files: vec!["a".to_string()],
            ..Step::default()
        };
        let mut text = out("key\npending");
        attach(&mut text, &step, false);
        assert_eq!(text.stdout, "key\npending\nskeleton: made a\n");
        let mut json = out("{\"done\":true}\n");
        attach(&mut json, &step, true);
        assert_eq!(
            json.stdout,
            "{\"done\":true,\"skeleton\":[\"skeleton: made a\"],\"skeleton_files\":[\"a\"]}\n"
        );
        let mut none = out("key\n");
        attach(&mut none, &Step::default(), false);
        assert_eq!(none.stdout, "key\n");
    }

    #[tokio::test]
    async fn ensure_names_an_ignored_made_path() {
        let t = repo_with_a_ledger();
        t.write(".gitignore", "/.codescout/*\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&first_add(), &cwd).await.lines;
        // The way out of the ignore comes before the add and the commit that need it.
        assert_eq!(
            lines,
            [
                "skeleton: made .codescout/harness.md",
                "skeleton: .gitignore ignores .codescout/harness.md; add the line !/.codescout/harness.md",
                "skeleton: git add .codescout/harness.md",
                "skeleton: git commit -m \"docs: the box skeleton\" -- .codescout/harness.md",
            ]
        );
        assert_eq!(
            std::fs::read_to_string(cwd.join(".gitignore")).unwrap(),
            "/.codescout/*\n"
        );
    }
}
