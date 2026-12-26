//! The skeleton step: the first bare `codescout box` call of a repository makes the root index
//! (`.codescout/harness.md`) and the root ledger (`runtime/runtime`) when they are missing, and says so in
//! lines that follow the view.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::guard::BranchGuard;
use super::new::{
    commit_commands, is_at_root, make_box, on_one_line, quoted_root, Made, Refusal, KEY_SPACE_HINT,
    ROOT_LEDGER_NAME,
};
use super::open::{git, root_ledger_is_missing, ROOT_INDEX};
use super::BoxArgs;
use crate::util::path_security::{is_linked_worktree, worktree_main_root};

/// The text of a new root index. Short and generic: the long reference is in the card
/// (`codescout box help`).
const INDEX_TEXT: &str = include_str!("skeleton/root-index.md");

/// The message of the commit that the lines propose.
const COMMIT_MESSAGE: &str = "docs: the box skeleton";

/// Whether the call is the root view: no key, no verb, no `--help`, and not `--json`.
/// JSON reads are strictly side-effect-free and never auto-initialize the skeleton.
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
/// gives `git add -f`; any other gives the line to add to `.gitignore`. The step does not edit
/// `.gitignore`; it is the user's file.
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

/// Whether the root index and the root ledger both exist at `root`.
fn index_and_ledger_exist(root: &Path) -> bool {
    root.join(ROOT_INDEX).exists() && !root_ledger_is_missing(root)
}

/// Make what the root box lacks and return the lines for the answer. Empty when the call is not the
/// root view, when nothing is missing, or when the repository cannot be resolved (the view says why).
/// In a linked worktree it makes nothing: one line names the call to make in the main checkout, and
/// no line when the main checkout has both parts.
pub(super) async fn ensure(args: &BoxArgs, cwd: &Path) -> Vec<String> {
    ensure_with(args, cwd, |a, c| async move { make_box(&a, &c).await }).await
}

/// [`ensure`] with the make of the ledger given: a test passes a fake, because the real make goes
/// through the `doc` door into the shared catalog.
async fn ensure_with<F, Fut>(args: &BoxArgs, cwd: &Path, make: F) -> Vec<String>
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
async fn ensure_waiting<F, Fut>(args: &BoxArgs, cwd: &Path, make: F, wait: Duration) -> Vec<String>
where
    F: FnOnce(BoxArgs, PathBuf) -> Fut,
    Fut: std::future::Future<Output = Result<Made, Refusal>>,
{
    if !is_bare_view(args) {
        return Vec::new();
    }
    let Ok(root) = super::project_root(args, cwd) else {
        return Vec::new();
    };
    let index_missing = !root.join(ROOT_INDEX).exists();
    let ledger_missing = root_ledger_is_missing(&root);
    if !index_missing && !ledger_missing {
        return Vec::new();
    }
    if is_linked_worktree(&root) {
        // The main checkout holds the skeleton of the repository: say something only when it
        // lacks a part.
        return match worktree_main_root(&root) {
            Some(main) if index_and_ledger_exist(&main) => Vec::new(),
            Some(main) => vec![format!(
                "skeleton: this is a linked worktree, where the skeleton step makes nothing; make the missing parts with: codescout box --project {}",
                quoted_root(&main)
            )],
            None => vec![
                "skeleton: this is a linked worktree, where the skeleton step makes nothing; run codescout box in the main checkout to make the missing parts"
                    .to_string(),
            ],
        };
    }
    let guard = BranchGuard::new(&root);
    guard.before_write();
    let mut lines = Vec::new();
    let mut made: Vec<String> = Vec::new();
    let mut also_commit: Vec<String> = Vec::new();
    let mut hidden_notes: Vec<String> = Vec::new();
    if index_missing {
        match make_index(&root) {
            Ok(true) => made.push(ROOT_INDEX.to_string()),
            Ok(false) => {}
            Err(e) => lines.push(format!(
                "skeleton: the index {ROOT_INDEX} was not made: {}",
                on_one_line(&e.to_string())
            )),
        }
    }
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
                // The `.hidden/` line of `.gitignore` is in the commit: say why. The other notes of
                // the make are not forwarded.
                hidden_notes = m.hidden_note.into_iter().collect();
            }
            // Two calls at once: the other one made it, and the view shows it. What this make wrote
            // before its refusal (the box readme, when it won that one) is this call's to commit.
            Err(refusal) if !root_ledger_is_missing(&root) => made.extend(refusal.wrote),
            // The same, a moment later: the other call holds the write lock while it makes the
            // ledger, and that lock is what refused this make. Wait for the ledger before saying
            // that none was made.
            Err(refusal)
                if is_write_lock_refusal(&refusal.reason)
                    && ledger_appears_within(&root, wait).await =>
            {
                made.extend(refusal.wrote)
            }
            Err(refusal) => {
                let mut line = format!(
                    "skeleton: the root ledger was not made: {}",
                    on_one_line(&refusal.reason)
                );
                // The remedy that `box new` prints under its refusal.
                if refusal.key_space_hint {
                    line.push_str("; ");
                    line.push_str(KEY_SPACE_HINT);
                }
                lines.push(line);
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
        let mut head = vec![format!("skeleton: made {}", made.join(", "))];
        head.extend(ignored_lines(&root, &made));
        head.extend(hidden_notes.iter().map(|n| format!("skeleton: {n}")));
        guard.wrote(&made);
        for rel in &also_commit {
            guard.carries(rel);
        }
        match guard.refusal() {
            Some(why) => {
                let why = format!("no commit line: {why}");
                head.extend(why.lines().map(|l| format!("skeleton: {l}")));
            }
            None => {
                head.push(format!("skeleton: {add}"));
                head.push(format!("skeleton: {commit}"));
            }
        }
        lines.splice(0..0, head);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::super::commit::tests::{repo_with_readme, T};
    use super::*;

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
        let lines = ensure(&args(None, None, false), &cwd).await;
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
        assert!(ensure(&args(None, None, false), &cwd).await.is_empty());
    }

    #[tokio::test]
    async fn ensure_from_a_subfolder_prints_git_dash_c() {
        let t = repo_with_a_ledger();
        let root = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&args(None, None, false), &root.join("docs")).await;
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
        assert!(ensure(&args(None, None, false), &cwd).await.is_empty());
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
            hidden_note: None,
            also_commit: Vec::new(),
        }
    }

    /// A refusal of the make says so on one line, and the index that was made is still said.
    #[tokio::test]
    async fn ensure_says_in_one_line_why_the_ledger_was_not_made() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure_with(&args(None, None, false), &cwd, |_, _| async {
            Err(Refusal::from("the folder holds\na file"))
        })
        .await;
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert_eq!(lines[0], "skeleton: made .codescout/harness.md");
        assert_eq!(
            lines[3],
            "skeleton: the root ledger was not made: the folder holds a file"
        );
        assert!(root_ledger_is_missing(&cwd));
    }

    /// A refusal that carries the key-space remedy says it too, as `box new` does: the agent that
    /// reads only the lines of the view gets the same sentence.
    // mutation: leave `refusal.key_space_hint` out of the line.
    #[tokio::test]
    async fn ensure_says_the_key_space_remedy_when_the_refusal_carries_it() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure_with(&args(None, None, false), &cwd, |_, _| async {
            Err(Refusal {
                reason: "the key of .codescout/box/templates/runtime/readme.md is taken".into(),
                key_space_hint: true,
                wrote: Vec::new(),
            })
        })
        .await;
        let line = lines.last().expect("a line");
        assert_eq!(
            line,
            &format!(
                "skeleton: the root ledger was not made: the key of .codescout/box/templates/runtime/readme.md is taken; {}",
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
        let lines = ensure_with(&args(None, None, false), &cwd, move |_, _| async move {
            write_ledger(&root);
            Err(Refusal::from("the box runtime exists"))
        })
        .await;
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
        let lines = ensure_with(&args(None, None, false), &cwd, move |_, _| async move {
            // The other call ends its ledger a little after this refusal.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                write_ledger(&root);
            });
            Err(Refusal::from(
                "write lock held by codescout-cli call doc.create",
            ))
        })
        .await;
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
        let lines = ensure_waiting(
            &args(None, None, false),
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
            lines.last().map(String::as_str),
            Some("skeleton: the root ledger was not made: write lock held by codescout:sid-a edit_file")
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
        let lines = ensure_with(&args(None, None, false), &cwd, move |_, _| async move {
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
        .await;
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
        let lines = ensure_with(&args(None, None, false), &cwd, move |a, _| async move {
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
        .await;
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

    /// The step forwards the make's typed `hidden_note` and no other note, whatever the other notes
    /// say: a note that names `.hidden/` for another reason is not the `.gitignore` line.
    #[tokio::test]
    async fn ensure_forwards_the_hidden_note_by_its_field_and_no_other_note() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let root = cwd.clone();
        let lines = ensure_with(&args(None, None, false), &cwd, move |_, _| async move {
            write_ledger(&root);
            let mut m = made(&root);
            m.notes = vec!["not copied, neither a verb nor a test: .hidden/x".to_string()];
            m.hidden_note = Some("the gitignore line is in the commit".to_string());
            Ok(m)
        })
        .await;
        assert!(
            lines.contains(&"skeleton: the gitignore line is in the commit".to_string()),
            "{lines:?}"
        );
        assert!(!lines.iter().any(|l| l.contains("not copied")), "{lines:?}");
    }

    #[tokio::test]
    async fn ensure_makes_nothing_for_any_call_but_the_bare_view() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        for a in [
            args(Some("help"), None, false),
            args(Some("new"), None, false),
            args(None, Some("add"), false),
            args(None, Some("check"), false),
            args(None, None, true),
        ] {
            assert!(ensure(&a, &cwd).await.is_empty(), "{a:?}");
        }
        assert!(!cwd.join(ROOT_INDEX).exists());
        assert!(root_ledger_is_missing(&cwd));
    }

    #[tokio::test]
    async fn ensure_in_a_linked_worktree_makes_nothing_and_names_the_main_checkout() {
        let t = repo_with_readme("---\ntitle: L\n---\n");
        let wt = t.repo.path().join("wt");
        t.g(&["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "side"]);
        let cwd = std::fs::canonicalize(&wt).unwrap();
        let lines = ensure(&args(None, None, false), &cwd).await;
        assert_eq!(lines.len(), 1, "{lines:?}");
        let main = std::fs::canonicalize(t.repo.path()).unwrap();
        assert!(
            lines[0].ends_with(&format!("codescout box --project {}", main.display())),
            "{lines:?}"
        );
        assert!(
            lines[0].contains("the skeleton step makes nothing"),
            "{lines:?}"
        );
        assert!(!cwd.join(ROOT_INDEX).exists());
        assert!(root_ledger_is_missing(&cwd));
        assert!(!main.join(ROOT_INDEX).exists());
    }

    /// The main checkout has both parts: a worktree call has nothing to say and makes nothing.
    #[tokio::test]
    async fn ensure_in_a_linked_worktree_is_silent_when_the_main_checkout_has_the_skeleton() {
        let t = repo_with_a_ledger();
        t.write(ROOT_INDEX, "mine\n");
        let wt = t.repo.path().join("wt");
        t.g(&["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "side"]);
        let cwd = std::fs::canonicalize(&wt).unwrap();
        assert!(ensure(&args(None, None, false), &cwd).await.is_empty());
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
        let lines = ensure(&args(None, None, false), &cwd).await;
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

    /// The main checkout has one of the two parts only: the worktree call still names the call that
    /// makes the other one (`&&` to `||` in `index_and_ledger_exist` would stay silent here).
    #[tokio::test]
    async fn ensure_in_a_linked_worktree_speaks_when_the_main_checkout_has_one_part_only() {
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
            let lines = ensure(&args(None, None, false), &cwd).await;
            assert_eq!(lines.len(), 1, "index_only={index_only}: {lines:?}");
            assert!(
                lines[0].contains("codescout box --project"),
                "index_only={index_only}: {lines:?}"
            );
        }
    }

    #[tokio::test]
    async fn ensure_names_an_ignored_made_path() {
        let t = repo_with_a_ledger();
        t.write(".gitignore", "/.codescout/*\n");
        let cwd = std::fs::canonicalize(t.repo.path()).unwrap();
        let lines = ensure(&args(None, None, false), &cwd).await;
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
