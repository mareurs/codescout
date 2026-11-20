//! `codescout box [<key> [<verb> [args…]]]` — open a box.
//!
//! A box is a collection of `docs/trackers/` together with the verbs in
//! `.codescout/scripts/<key>/` and the state in `.codescout/state/<key>/`. The root box is the
//! repository itself: its index is `.codescout/harness.md` and its verbs sit directly in
//! `.codescout/scripts/`.
//!
//! Opening a collection's box lists the verbs from the file names and the first docstring line and
//! starts no Python. The root view runs `py status`, which starts the interpreter when the
//! environment is current.
//!
//! Exit codes: `0` shown, `2` not shown (a `NOT SHOWN — <reason>` line, as on `codescout
//! hot-view`) or a refusal (a `NOT DONE — <reason>` line). A verb's own exit code passes through.
//! `check` adds `1` (findings) and passes through a non-zero `check.py` code. Running a verb adds
//! `1` when the commit step failed (a hook refused, or the commit could not be identified).

pub mod check;
pub mod commit;
mod names;
pub mod open;
pub mod run_verb;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use chrono::{NaiveDate, Utc};
use clap::Args;
use serde_json::json;

use crate::cli::hot_view::{not_shown, one_line, Outcome};
use crate::librarian::current_project::lookup_git_root;
use crate::util::self_exe::self_exe;

pub use names::{plain_name, verbs, Verb};
pub use open::ROOT_INDEX;

#[derive(Debug, Args)]
pub struct BoxArgs {
    /// The box key (a collection key such as `frictions`). Without one, the root box opens.
    pub key: Option<String>,
    /// The verb to run in the box; `check` is the box's own check, not a verb: it reports the
    /// collection's findings, then runs `check.py` if the box has one.
    pub verb: Option<String>,
    /// Arguments for the verb, passed as they are (hyphen values included).
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub args: Vec<String>,
    /// Project root override (defaults to cwd). The git root at or above it is used. A relative
    /// path is taken from the current directory.
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// Emit one JSON object on stdout instead of text.
    #[arg(long)]
    pub json: bool,
}

/// `NOT DONE — <reason>` on stdout, exit 2: the dispatcher refused to act.
fn not_done(json: bool, reason: &str) -> Outcome {
    let stdout = if json {
        format!("{}\n", json!({"done": false, "not_done": reason}))
    } else {
        format!("NOT DONE — {reason}\n")
    };
    Outcome { code: 2, stdout }
}

fn show(args: &BoxArgs, cwd: &Path, today: NaiveDate, exe: Result<&Path, &str>) -> Result<Outcome> {
    let start = cwd.join(args.project.as_deref().unwrap_or(Path::new(".")));
    let start = std::fs::canonicalize(&start)
        .with_context(|| format!("cannot resolve {}", start.display()))?;
    let root = lookup_git_root(&start)
        .ok_or_else(|| anyhow!("{} is not inside a git repository", start.display()))?;
    match (args.key.as_deref(), args.verb.as_deref()) {
        (None, None) => open::open_root(&root, exe, today, args.json),
        (Some(key), None) => open::open_box(&root, key, today, args.json),
        // `key` is filled before `verb`, so a verb always comes with a key.
        (Some(key), Some(verb)) => run_a_verb(args, &root, key, verb, exe),
        (None, Some(_)) => Ok(not_done(args.json, "a verb needs a box key")),
    }
}

/// Run the verb `verb` of the box `key`. The verb's own output goes straight to the terminal, so
/// the outcome carries its exit code and no text; a refusal is a `NOT DONE` outcome.
fn run_a_verb(
    args: &BoxArgs,
    root: &Path,
    key: &str,
    verb: &str,
    exe: Result<&Path, &str>,
) -> Result<Outcome> {
    // `check` is the box's own command, never an ordinary verb: it reports first, and never commits.
    if verb == "check" {
        return check::check_box(
            exe,
            root,
            key,
            args.json,
            &args.args,
            &mut std::io::stdout(),
        );
    }
    let exe = match exe {
        Ok(exe) => exe,
        Err(why) => return Ok(not_done(args.json, &format!("no codescout binary: {why}"))),
    };
    match run_verb::run_and_commit(exe, root, key, verb, &args.args) {
        Ok(code) => Ok(Outcome {
            code,
            stdout: String::new(),
        }),
        Err(e) => match e.downcast::<run_verb::NotDone>() {
            Ok(refused) => Ok(not_done(args.json, &refused.0)),
            Err(e) => Ok(not_done(args.json, &one_line(&e))),
        },
    }
}

/// Decide the outcome of `args`, resolving `--project` against `cwd` and judging staleness against
/// `today`. `exe` is the `codescout` binary the `py status` line asks (`Err` carries why there is
/// none). It returns no error: whatever stops it becomes a `NOT SHOWN` outcome with code 2.
pub fn evaluate(args: &BoxArgs, cwd: &Path, today: NaiveDate, exe: Result<&Path, &str>) -> Outcome {
    show(args, cwd, today, exe).unwrap_or_else(|e| not_shown(args.json, &one_line(&e)))
}

/// Evaluate with the current directory, today's date and this binary, print, and exit with the
/// code when it is not `0`.
pub async fn run(args: BoxArgs) -> Result<()> {
    use std::io::Write;

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let exe = self_exe();
    let exe_ref = exe.as_deref().map_err(|e| e.to_string());
    let out = evaluate(
        &args,
        &cwd,
        Utc::now().date_naive(),
        exe_ref.as_ref().map(|p| &**p).map_err(|s| s.as_str()),
    );
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(out.stdout.as_bytes());
    let _ = stdout.flush();
    if out.code != 0 {
        std::process::exit(out.code);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 15).unwrap()
    }

    /// A temp directory with a `.git` folder, the fixture of `hot_view`'s tests.
    struct Repo {
        dir: tempfile::TempDir,
    }

    impl Repo {
        /// A real, empty git repository: an empty `.git` folder would let `git` search the parent
        /// folders, and read the state of whatever repository holds the temp directory.
        fn new() -> Repo {
            let repo = Repo {
                dir: tempfile::tempdir().unwrap(),
            };
            // Without the variables that redirect git, which the caller may export (bug 768aba4b6416840c).
            let mut init = std::process::Command::new("git");
            init.arg("init").arg("-q").arg(repo.path());
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                init.env_remove(var);
            }
            let init = init.status().unwrap();
            assert!(init.success(), "git init");
            repo
        }

        fn path(&self) -> &Path {
            self.dir.path()
        }

        fn write(&self, rel: &str, text: &str) {
            let p = self.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        fn ledger(&self, key: &str) {
            self.write(
                &format!("docs/trackers/ledgers/{key}/readme.md"),
                "---\ntitle: L\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nThe readme body.\n",
            );
        }

        fn entry(&self, key: &str, name: &str) {
            self.write(
                &format!("docs/trackers/ledgers/{key}/{name}.md"),
                "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n---\n",
            );
        }

        fn run(&self, key: Option<&str>, json: bool) -> Outcome {
            let args = BoxArgs {
                key: key.map(str::to_string),
                verb: None,
                args: Vec::new(),
                project: Some(self.path().to_path_buf()),
                json,
            };
            evaluate(&args, self.path(), today(), Err("no binary in a unit test"))
        }
    }

    fn parse(out: &Outcome) -> Value {
        serde_json::from_str(&out.stdout)
            .unwrap_or_else(|e| panic!("stdout is JSON ({e}): {out:?}"))
    }

    #[test]
    fn check_is_dispatched_to_the_check_command_and_a_missing_box_is_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        let args = |key: &str| BoxArgs {
            key: Some(key.into()),
            verb: Some("check".into()),
            args: Vec::new(),
            project: Some(r.path().to_path_buf()),
            json: true,
        };
        // No `check.py`, so no binary is needed: the report is the whole result.
        let out = evaluate(
            &args("l"),
            r.path(),
            today(),
            Err("no binary in a unit test"),
        );
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        assert_eq!(v["shown"], true);
        assert_eq!(v["box_check"]["ran"], false);
        assert!(!r.path().join(".codescout/state").exists(), "nothing ran");

        let out = evaluate(&args("nope"), r.path(), today(), Err("none"));
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(parse(&out)["shown"], false, "{out:?}");
    }

    #[test]
    fn a_verb_that_cannot_start_is_not_done_and_not_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        r.write(".codescout/scripts/l/file.py", "\"\"\"F.\"\"\"\n");
        let args = BoxArgs {
            key: Some("l".into()),
            verb: Some("file".into()),
            args: Vec::new(),
            project: Some(r.path().to_path_buf()),
            json: false,
        };
        let out = evaluate(
            &args,
            r.path(),
            today(),
            Ok(Path::new("/nonexistent/codescout")),
        );
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(out.stdout.contains("/nonexistent/codescout"), "{out:?}");
    }

    #[test]
    fn opening_a_box_lists_a_verb_and_forgets_it_when_deleted() {
        let r = Repo::new();
        r.ledger("l");
        let readme_before =
            std::fs::read_to_string(r.path().join("docs/trackers/ledgers/l/readme.md")).unwrap();
        r.write(
            ".codescout/scripts/l/file.py",
            "\"\"\"File one finding.\n\nMore.\"\"\"\nimport os\n",
        );
        let out = r.run(Some("l"), false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("The readme body."), "{out:?}");
        assert!(
            !out.stdout.contains("entry_kinds"),
            "no frontmatter: {out:?}"
        );
        assert!(out.stdout.contains("hot view: l "), "{out:?}");
        assert!(
            out.stdout.contains("verbs:\n- file: File one finding.\n"),
            "{out:?}"
        );

        std::fs::remove_file(r.path().join(".codescout/scripts/l/file.py")).unwrap();
        let out = r.run(Some("l"), false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("verbs: none\n"), "{out:?}");
        assert!(!out.stdout.contains("- file:"), "{out:?}");
        let readme_after =
            std::fs::read_to_string(r.path().join("docs/trackers/ledgers/l/readme.md")).unwrap();
        assert_eq!(readme_before, readme_after, "the readme was not edited");
    }

    #[test]
    fn a_verb_without_a_docstring_has_an_empty_description() {
        let r = Repo::new();
        r.ledger("l");
        r.write(".codescout/scripts/l/bare.py", "print('x')\n");
        let out = r.run(Some("l"), false);
        assert!(out.stdout.contains("verbs:\n- bare:\n"), "{out:?}");
    }

    #[test]
    fn an_unknown_box_exits_2_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        let out = r.run(Some("nope"), false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(out.stdout.contains("nope"), "{out:?}");
        assert_eq!(out.stdout.lines().count(), 1, "one line: {out:?}");
    }

    #[test]
    fn a_key_with_a_slash_exits_2_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        let out = r.run(Some("l/../x"), false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(out.stdout.contains("not a plain name"), "{out:?}");
        assert_eq!(out.stdout.lines().count(), 1, "one line: {out:?}");
    }

    #[test]
    fn a_collection_with_verbs_has_no_collection_invalid_finding() {
        let r = Repo::new();
        r.ledger("l");
        r.entry("l", "one");
        r.write(".codescout/scripts/l/file.py", "\"\"\"File.\"\"\"\n");
        r.write(".codescout/state/l/seen.json", "{}\n");
        let hot = crate::cli::hot_view::evaluate(
            &crate::cli::hot_view::HotViewArgs {
                collection: "l".into(),
                project: Some(r.path().to_path_buf()),
                json: false,
            },
            r.path(),
            today(),
        );
        assert_eq!(hot.code, 0, "{hot:?}");
        assert!(!hot.stdout.contains("problems found"), "{hot:?}");
        let out = r.run(Some("l"), false);
        assert!(!out.stdout.contains("problems found"), "{out:?}");
        assert!(out.stdout.contains("- [[one]]"), "{out:?}");
    }

    #[test]
    fn the_root_names_a_script_folder_whose_box_is_gone() {
        let r = Repo::new();
        r.ledger("l");
        r.write(".codescout/scripts/gone/x.py", "\"\"\"X.\"\"\"\n");
        r.write(".codescout/state/lost/s.json", "{}\n");
        r.write(".codescout/scripts/l/file.py", "\"\"\"File.\"\"\"\n");
        let out = r.run(None, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("gone"), "{out:?}");
        assert!(out.stdout.contains(".codescout/scripts/gone"), "{out:?}");
        assert!(out.stdout.contains(".codescout/state/lost"), "{out:?}");
        assert!(
            !out.stdout.contains("box missing: .codescout/scripts/l"),
            "a live box is not named: {out:?}"
        );
    }

    #[test]
    fn the_root_prints_the_index_the_state_lines_and_the_collections() {
        let r = Repo::new();
        r.write(".codescout/harness.md", "# Harness\nIndex text.\n");
        r.ledger("l");
        r.entry("l", "one");
        r.write(".codescout/scripts/top.py", "\"\"\"Top verb.\"\"\"\n");
        r.write(".codescout/memories/a.md", "x");
        r.write(".codescout/memories/research/b.md", "x");
        r.write(".codescout/memories/a.anchors.toml", "x");
        let out = r.run(None, false);
        assert_eq!(out.code, 0, "{out:?}");
        let t = &out.stdout;
        assert!(t.starts_with("# Harness\nIndex text.\n"), "{out:?}");
        let repository = crate::librarian::identity::repo_name::suggest(r.path());
        for needle in [
            format!("repository: {repository}\n"),
            format!("codescout: {}\n", env!("CARGO_PKG_VERSION")),
            format!("os: {} {}\n", std::env::consts::OS, std::env::consts::ARCH),
            "dirty paths: 2\n".to_string(),
            "python environment: unknown (no binary in a unit test)\n".to_string(),
            "- l (ledger): 1 hot\n".to_string(),
            "root verbs:\n- top: Top verb.\n".to_string(),
            "memory topics: 2 (list them with memory(action=\"list\"))\n".to_string(),
        ] {
            assert!(t.contains(&needle), "missing {needle:?}: {out:?}");
        }
    }

    /// A linked worktree's folder name is not the repository's name: the name is the main
    /// checkout's `repo.toml`.
    #[test]
    fn a_linked_worktree_reports_the_repositorys_name_not_its_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("main-folder");
        let wt = tmp.path().join("wt-folder");
        let admin = main.join(".git/worktrees/wt-folder");
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        crate::librarian::identity::repo_name::write(
            &main,
            &crate::librarian::identity::repo_name::RepoName::parse("the-real-name").unwrap(),
        )
        .unwrap();
        let args = BoxArgs {
            key: None,
            verb: None,
            args: Vec::new(),
            project: Some(wt.clone()),
            json: false,
        };
        let out = evaluate(&args, &wt, today(), Err("-"));
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains("repository: the-real-name\n"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("wt-folder"), "{out:?}");
    }

    #[test]
    fn a_missing_index_is_one_line() {
        let r = Repo::new();
        let out = r.run(None, false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("The root index .codescout/harness.md is missing.\n"),
            "{out:?}"
        );
        assert!(out.stdout.contains("root verbs: none\n"), "{out:?}");
    }

    #[test]
    fn json_shapes() {
        let r = Repo::new();
        r.ledger("l");
        r.write(".codescout/scripts/l/file.py", "\"\"\"File.\"\"\"\n");
        let root = parse(&r.run(None, true));
        assert_eq!(root["shown"], true, "{root}");
        assert_eq!(root["collections"][0]["key"], "l", "{root}");
        let key = parse(&r.run(Some("l"), true));
        assert_eq!(key["shown"], true, "{key}");
        assert_eq!(key["verbs"][0]["name"], "file", "{key}");
        assert_eq!(key["verbs"][0]["description"], "File.", "{key}");
        assert_eq!(key["hot_view"]["shown"], true, "{key}");
        let bad = r.run(Some("nope"), true);
        assert_eq!(bad.code, 2, "{bad:?}");
        let bad = parse(&bad);
        assert_eq!(bad["shown"], false, "{bad}");
        assert!(bad["not_shown"].as_str().unwrap().contains("nope"), "{bad}");
    }

    #[test]
    fn running_a_verb_without_a_binary_is_not_done() {
        let r = Repo::new();
        r.ledger("l");
        let args = BoxArgs {
            key: Some("l".into()),
            verb: Some("file".into()),
            args: vec!["--x".into()],
            project: Some(r.path().to_path_buf()),
            json: false,
        };
        let out = evaluate(&args, r.path(), today(), Err("-"));
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(out.stdout, "NOT DONE — no codescout binary: -\n");
    }

    #[test]
    fn the_python_line_says_unknown_when_the_binary_cannot_be_spawned() {
        let r = Repo::new();
        let line = open::python_line(Path::new("/nonexistent/codescout"), r.path());
        assert!(line.starts_with("python environment: unknown ("), "{line}");
    }
}
