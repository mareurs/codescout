//! `codescout hot-view <collection>` — print the live entries of one lifecycle collection that
//! want attention now.
//!
//! A thin adapter over [`lifecycle::hot_view`](crate::librarian::lifecycle::hot_view): it resolves
//! the repository root, loads the collection from the working tree and prints the view. It reads
//! no catalog and no git object, and writes nothing. An entry file that cannot be read does not
//! close the view: the rest is shown and the unread files are named.
//!
//! Exit codes: `0` the view was printed, `2` it could not be (no repository, a bad, unknown or
//! ambiguous key, a broken readme, an archived collection). The command itself never exits `1`.
//! A `2` that this code produced prints `NOT SHOWN — <reason>` on stdout, so a session-start hook
//! can degrade open and say why.
//!
//! A `2` with EMPTY stdout is an argument error from the parser, not from this code: a binary
//! that lacks this command (version skew: a hook ships separately) says `unrecognized
//! subcommand` on stderr, and any usage error of this binary (a missing positional, an unknown
//! flag) does the same. A panic exits `101`. So a consumer must treat any non-zero exit as "not
//! shown" and read a reason only when stdout starts with `NOT SHOWN — ` (text mode) or parses as
//! an object with `"shown": false` (`--json`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use chrono::{NaiveDate, Utc};
use clap::Args;
use serde_json::{json, Value};

use crate::cli::boxes::judge::{judge_box, reasons_of};
use crate::cli::boxes::read::{clipped, clipped_to, UNREAD_PATH_CLIP};
use crate::librarian::current_project::lookup_git_root;
use crate::librarian::identity::key::Key;
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::collection::{load_collection_lenient, LoadedCollection};
use crate::librarian::lifecycle::hot_view::{
    hot_view, hot_view_with_unblocks, render_markdown, schema_ranks_by_unblocks, EndedCollection,
    HotView, SCOPE,
};

#[derive(Debug, Args)]
pub struct HotViewArgs {
    /// The collection: its address `<box>/<collection>`, such as `quality/bugs`, or its bare name,
    /// such as `bugs`, when one box holds it.
    pub collection: String,
    /// Project root override (defaults to cwd). The git root at or above it is read. A relative
    /// path is taken from the current directory.
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// Emit one JSON object on stdout instead of text.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug)]
/// What a run decided and what it prints. [`run`] prints it and exits with `code`.
pub struct Outcome {
    /// `0` shown, `2` not shown.
    pub code: i32,
    pub stdout: String,
}

/// The reason on one line: a path in the text may hold a newline.
pub(crate) fn one_line(e: &anyhow::Error) -> String {
    format!("{e:#}")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn not_shown(json: bool, reason: &str) -> Outcome {
    let stdout = if json {
        format!("{}\n", json!({"shown": false, "not_shown": reason}))
    } else {
        format!("NOT SHOWN — {reason}\n")
    };
    Outcome { code: 2, stdout }
}

/// Decide the outcome of `args`, resolving `--project` against `cwd` and judging staleness against
/// `today`. It returns no error: whatever stops it from asking becomes a `NOT SHOWN` outcome with
/// code 2.
pub fn evaluate(args: &HotViewArgs, cwd: &Path, today: NaiveDate) -> Outcome {
    show(args, cwd, today, true, None).unwrap_or_else(|e| not_shown(args.json, &one_line(&e)))
}

/// [`evaluate`] for a caller that prints its own line about the unread files (the open view of a
/// box): the text has no list of them. The `--json` object has `unread` either way. The caller
/// judged the box already and passes the flags (`judge::reasons_of`), or why it could not, so the
/// repository is listed once for the open view.
pub(crate) fn evaluate_without_unread_note(
    args: &HotViewArgs,
    cwd: &Path,
    today: NaiveDate,
    graph: &RepoGraph,
    suspects: Suspects,
) -> Outcome {
    show(args, cwd, today, false, Some((graph, suspects)))
        .unwrap_or_else(|e| not_shown(args.json, &one_line(&e)))
}

/// The flags of a judged box, by entry key, or why it could not be judged.
type Suspects = Result<BTreeMap<Key, String>, String>;

/// Build `HotView` for `loaded`, evaluating the repository `WorkDag` read-only only when
/// `loaded.schema()` declares the virtual `unblocks` rank term in `ranking.rank`.
pub(crate) fn build_collection_hot_view(
    graph: &RepoGraph,
    loaded: &LoadedCollection,
    today: NaiveDate,
    suspects: &BTreeMap<Key, String>,
) -> std::result::Result<HotView, EndedCollection> {
    if schema_ranks_by_unblocks(loaded.schema()) {
        let dag = graph.work_dag();
        let unblocks: BTreeMap<Key, usize> = loaded
            .node()
            .entries
            .iter()
            .map(|e| {
                (
                    e.key.clone(),
                    dag.unblocks_for_path_or_key(&e.rel_path, e.key.as_str()),
                )
            })
            .collect();
        hot_view_with_unblocks(loaded, today, suspects, &unblocks)
    } else {
        hot_view(loaded, today, suspects)
    }
}

/// `judged`: the caller's graph with the flags it judged, or why it could not; `None` judges the box here.
fn show(
    args: &HotViewArgs,
    cwd: &Path,
    today: NaiveDate,
    note_unread: bool,
    judged: Option<(&RepoGraph, Suspects)>,
) -> Result<Outcome> {
    let start = cwd.join(args.project.as_deref().unwrap_or(Path::new(".")));
    let start = std::fs::canonicalize(&start)
        .with_context(|| format!("cannot resolve {}", start.display()))?;
    let root = lookup_git_root(&start)
        .ok_or_else(|| anyhow!("{} is not inside a git repository", start.display()))?;
    // Read only: an entry file that cannot be read does not close the view, and is named.
    let loaded = load_collection_lenient(&root, &args.collection)?;
    // A box that could not be judged shows no flag: the view says so, since no flag would read as
    // "nothing is suspect".
    let own_graph;
    let (graph, judged) = match judged {
        Some((graph, suspects)) => (graph, suspects),
        None => {
            own_graph = RepoGraph::new(&root);
            let suspects = judge_box(&own_graph, &loaded)
                .map(|j| reasons_of(&j))
                .map_err(|e| one_line(&e));
            (&own_graph, suspects)
        }
    };
    let (suspects, not_judged) = match judged {
        Ok(flags) => (flags, None),
        Err(why) => (BTreeMap::new(), Some(why)),
    };
    let view = build_collection_hot_view(graph, &loaded, today, &suspects)?;
    let problems = loaded.tree.problems.len();

    let stdout = if args.json {
        let mut value = serde_json::to_value(&view)?;
        let obj = value
            .as_object_mut()
            .ok_or_else(|| anyhow!("the hot view did not serialise to an object"))?;
        obj.insert("shown".to_string(), Value::Bool(true));
        obj.insert("problems".to_string(), json!(problems));
        obj.insert(
            "unread".to_string(),
            loaded
                .unread
                .iter()
                .map(|u| json!({"path": u.rel_path, "reason": u.reason}))
                .collect(),
        );
        obj.insert("scope".to_string(), json!(SCOPE));
        if let Some(why) = &not_judged {
            obj.insert("suspect_flags_not_judged".to_string(), json!(why));
        }
        format!("{value}\n")
    } else {
        let mut text = render_markdown(&view);
        if problems > 0 {
            text.push_str(&format!(
                "({problems} problems found while reading this folder; an entry file with a problem is not listed. Run the doctor for detail.)\n"
            ));
        }
        if let Some(why) = &not_judged {
            text.push_str(&format!("(suspect flags not judged: {why})\n"));
        }
        if note_unread && !loaded.unread.is_empty() {
            let files = if loaded.unread.len() == 1 {
                "file"
            } else {
                "files"
            };
            text.push_str(&format!("{} {files} not read:\n", loaded.unread.len()));
            for u in &loaded.unread {
                text.push_str(&format!(
                    "  {}: {}\n",
                    clipped_to(&u.rel_path, UNREAD_PATH_CLIP),
                    clipped(&u.reason)
                ));
            }
        }
        text
    };
    Ok(Outcome { code: 0, stdout })
}

/// Evaluate with the current directory and today's date, print, and exit with the code when it is
/// not `0`.
pub async fn run(args: HotViewArgs) -> Result<()> {
    use std::io::Write;

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let out = evaluate(&args, &cwd, Utc::now().date_naive());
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

    /// A temp directory with a `.git` folder: `lookup_git_root` only asks that `.git` exists, and
    /// the command reads the working tree, never git.
    struct Repo {
        dir: tempfile::TempDir,
    }

    impl Repo {
        fn new() -> Repo {
            let repo = Repo {
                dir: tempfile::tempdir().unwrap(),
            };
            std::fs::create_dir(repo.path().join(".git")).unwrap();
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

        /// The readme of the ledger `key`, declaring `open`, `waiting` (blocked), `later`
        /// (deferred) and `fixed` (terminal).
        fn ledger(&self, key: &str) {
            self.write(
                &format!("docs/boxes/{key}/{key}/readme.md"),
                "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, waiting: blocked, later: deferred, fixed: terminal}\ninitial_status: open\n---\n",
            );
        }

        fn entry(&self, key: &str, name: &str, status: &str, since: &str, extra: &str) {
            self.write(
                &format!("docs/boxes/{key}/{key}/{name}.md"),
                &format!(
                    "---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: {since}\ncreated: {since}\n{extra}---\n"
                ),
            );
        }

        fn args(&self, key: &str, json: bool) -> HotViewArgs {
            HotViewArgs {
                collection: key.to_string(),
                project: Some(self.path().to_path_buf()),
                json,
            }
        }

        fn run(&self, key: &str, json: bool) -> Outcome {
            evaluate(&self.args(key, json), self.path(), today())
        }
    }

    fn parse(out: &Outcome) -> Value {
        serde_json::from_str(&out.stdout)
            .unwrap_or_else(|e| panic!("stdout is JSON ({e}): {out:?}"))
    }

    #[test]
    fn it_shows_the_hot_entries_and_the_scope_line() {
        let r = Repo::new();
        r.ledger("l");
        r.entry("l", "new", "open", "2026-11-10", "");
        let out = r.run("l", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.starts_with("hot view: l (docs/boxes/l/l): 1 of 1 hot, 1 live. Scope: this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran.\n"),
            "{out:?}"
        );
        assert!(
            out.stdout.contains("- [[new]] t: open since 2026-11-10\n"),
            "{out:?}"
        );
        assert!(!out.stdout.contains("problems found"), "{out:?}");
    }

    // mutation: read `collection` as a plain key only, so an address is refused, or let a bare name
    // that two boxes hold show one of them.
    // mutation: read `collection` as a plain key only, so an address is refused, or let a bare name
    // that two boxes hold show one of them. The boxes are not `runtime`, which wins a bare name.
    #[test]
    fn an_address_shows_its_collection_and_a_shared_bare_name_names_both() {
        let r = Repo::new();
        let readme = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\n";
        r.write("docs/boxes/quality/inbox/readme.md", readme);
        r.write("docs/boxes/work/inbox/readme.md", readme);
        let out = r.run("quality/inbox", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("hot view: inbox (docs/boxes/quality/inbox): "),
            "{out:?}"
        );
        let out = r.run("inbox", false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("quality/inbox") && out.stdout.contains("work/inbox"),
            "{out:?}"
        );
    }

    // mutation: make a bare name that the runtime box holds ambiguous again, or show another box.
    #[test]
    fn a_shared_bare_name_shows_the_runtime_collection() {
        let r = Repo::new();
        let readme = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\n";
        r.write("docs/boxes/quality/inbox/readme.md", readme);
        r.write("docs/boxes/runtime/inbox/readme.md", readme);
        let out = r.run("inbox", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("hot view: inbox (docs/boxes/runtime/inbox): "),
            "{out:?}"
        );
    }

    #[test]
    fn an_empty_collection_prints_zero_hot_and_exits_0() {
        let r = Repo::new();
        r.ledger("l");
        let out = r.run("l", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("0 of 0 hot"), "{out:?}");
    }

    #[test]
    fn an_unknown_collection_exits_2_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        let out = r.run("nope", false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(out.stdout.contains("nope"), "names the key: {out:?}");
    }

    #[test]
    fn a_badly_spelt_key_exits_2_not_shown() {
        let r = Repo::new();
        r.ledger("l");
        let out = r.run("Bad Key", false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert_eq!(out.stdout.lines().count(), 1, "one line: {out:?}");
    }

    #[test]
    fn a_project_that_is_not_a_git_repository_exits_2_not_shown() {
        let dir = tempfile::tempdir().unwrap();
        if lookup_git_root(dir.path()).is_some() {
            eprintln!(
                "skipped: the temp dir {} lies inside a git work tree, so it is not a non-repo",
                dir.path().display()
            );
            return;
        }
        let args = HotViewArgs {
            collection: "l".to_string(),
            project: Some(dir.path().to_path_buf()),
            json: false,
        };
        let out = evaluate(&args, dir.path(), today());
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(out.stdout.contains("git"), "{out:?}");
    }

    #[test]
    fn an_entry_file_with_a_problem_is_named_in_the_problems_line() {
        let r = Repo::new();
        r.ledger("l");
        r.entry("l", "good", "open", "2026-11-10", "");
        r.write("docs/boxes/l/l/broken.md", "---\nentry_kind: [\n---\n");
        let out = r.run("l", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.contains("- [[good]] "),
            "the good entry stays listed: {out:?}"
        );
        assert!(!out.stdout.contains("[[broken]]"), "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert_eq!(
            last,
            "(1 problems found while reading this folder; an entry file with a problem is not listed. Run the doctor for detail.)",
            "{out:?}"
        );
    }

    #[test]
    fn a_file_that_is_not_utf8_is_named_and_the_rest_of_the_collection_is_shown() {
        let r = Repo::new();
        r.ledger("l");
        r.entry("l", "good", "open", "2026-11-10", "");
        std::fs::write(
            r.path().join("docs/boxes/l/l/bad.md"),
            [0xffu8, 0xfe, b'\n'],
        )
        .unwrap();
        let out = r.run("l", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("- [[good]] "), "{out:?}");
        assert!(
            !out.stdout.contains("problems found"),
            "an unread file is not a second, misleading problem: {out:?}"
        );
        let lines: Vec<&str> = out.stdout.lines().collect();
        let n = lines.len();
        assert_eq!(lines[n - 2], "1 file not read:", "{out:?}");
        assert!(
            lines[n - 1].starts_with("  docs/boxes/l/l/bad.md: "),
            "{out:?}"
        );
    }

    #[test]
    fn json_lists_the_unread_files_and_a_clean_collection_lists_none() {
        let r = Repo::new();
        r.ledger("l");
        std::fs::write(
            r.path().join("docs/boxes/l/l/bad.md"),
            [0xffu8, 0xfe, b'\n'],
        )
        .unwrap();
        let v = parse(&r.run("l", true));
        assert_eq!(v["problems"], 0, "{v}");
        let unread = v["unread"].as_array().unwrap();
        assert_eq!(unread.len(), 1, "{v}");
        assert_eq!(unread[0]["path"], "docs/boxes/l/l/bad.md");
        assert!(
            unread[0]["reason"].as_str().is_some_and(|s| !s.is_empty()),
            "{v}"
        );
        let clean = Repo::new();
        clean.ledger("l");
        assert_eq!(parse(&clean.run("l", true))["unread"], json!([]));
    }

    // mutation: print the path and reason of an unread file raw (no flattening, no clip). A line
    // separator in a file name would split the footer into lines of its own, in the context a
    // session starts with.
    #[test]
    fn an_unread_file_with_a_line_separator_and_a_long_name_reads_on_one_clipped_line() {
        let r = Repo::new();
        r.ledger("l");
        let name = format!("a\u{2028}b\u{2029}c{}", "x".repeat(230));
        std::fs::write(
            r.path().join(format!("docs/boxes/l/l/{name}.md")),
            [0xffu8, 0xfe, b'\n'],
        )
        .unwrap();
        let out = r.run("l", false);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            !out.stdout.contains(['\u{2028}', '\u{2029}']),
            "no line separator reaches the text: {out:?}"
        );
        let footer = out
            .stdout
            .lines()
            .skip_while(|l| *l != "1 file not read:")
            .collect::<Vec<_>>();
        assert_eq!(footer.len(), 2, "the footer is two lines: {out:?}");
        let (path, reason) = footer[1].trim_start().split_once(": ").unwrap();
        assert!(
            path.starts_with("docs/boxes/l/l/a b c"),
            "separators read as spaces: {path:?}"
        );
        assert_eq!(path.chars().count(), 200, "{path:?}");
        assert!(path.ends_with('…'), "{path:?}");
        assert!(reason.chars().count() <= 100, "{reason:?}");
    }

    #[test]
    fn json_failure_is_a_json_object() {
        let r = Repo::new();
        r.ledger("l");
        let out = r.run("nope", true);
        assert_eq!(out.code, 2, "{out:?}");
        let v = parse(&out);
        assert_eq!(v["shown"], false, "{out:?}");
        assert!(v["not_shown"].is_string(), "{out:?}");
        assert_eq!(v.as_object().unwrap().len(), 2, "{out:?}");
    }

    #[test]
    fn json_success_has_exactly_the_documented_keys() {
        let r = Repo::new();
        r.ledger("l");
        r.entry("l", "new", "open", "2026-11-10", "");
        r.entry(
            "l",
            "due",
            "waiting",
            "2026-09-10",
            "revisit_by: 2026-11-01\n",
        );
        let out = r.run("l", true);
        assert_eq!(out.code, 0, "{out:?}");
        let v = parse(&out);
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        let mut want = vec![
            "shown",
            "collection",
            "dir",
            "entries",
            "hot",
            "hidden",
            "hidden_flagged",
            "live",
            "unclassified",
            "cap",
            "stale_after_days",
            "problems",
            "unread",
            "scope",
        ];
        want.sort_unstable();
        assert_eq!(keys, want, "{out:?}");
        assert_eq!(v["shown"], true);
        assert_eq!(v["collection"], "l");
        assert_eq!(v["problems"], 0);
        assert_eq!(
            v["scope"],
            "this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran"
        );

        let entries = v["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{out:?}");
        let reason_of = |key: &str| {
            let e = entries
                .iter()
                .find(|e| e["row"]["key"] == key)
                .unwrap_or_else(|| panic!("no entry {key}: {out:?}"));
            let mut ks: Vec<&str> = e.as_object().unwrap().keys().map(String::as_str).collect();
            ks.sort_unstable();
            assert_eq!(ks, ["idle_days", "reason", "row", "stale"], "{e}");
            e["reason"].clone()
        };
        assert_eq!(reason_of("new"), "open");
        assert_eq!(reason_of("due"), "revisit_due");
    }

    #[test]
    fn json_success_counts_the_problems() {
        let r = Repo::new();
        r.ledger("l");
        r.write("docs/boxes/l/l/broken.md", "---\nentry_kind: [\n---\n");
        let out = r.run("l", true);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(parse(&out)["problems"], 1, "{out:?}");
    }

    #[test]
    fn a_nonexistent_project_exits_2_not_shown() {
        // The parent repository holds a good ledger `l`: without the `canonicalize` that refuses a
        // path that does not exist, `lookup_git_root` would walk up from `typo` and show it.
        let r = Repo::new();
        r.ledger("l");
        let args = HotViewArgs {
            collection: "l".to_string(),
            project: Some(r.path().join("typo")),
            json: false,
        };
        let out = evaluate(&args, r.path(), today());
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(out.stdout.contains("cannot resolve"), "{out:?}");
    }

    #[test]
    fn a_broken_readme_exits_2_with_a_one_line_reason() {
        let r = Repo::new();
        r.write("docs/boxes/l/l/readme.md", "---\ntitle: [unclosed\n---\n");
        let out = r.run("l", false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(
            out.stdout.contains("the collection cannot be loaded"),
            "the Broken guard answers: {out:?}"
        );
        assert_eq!(out.stdout.trim_end().lines().count(), 1, "{out:?}");
    }

    /// A reason that spans lines (here a path with a newline in its name) is flattened to one, so a
    /// hook can read the whole reason from the first line. Neither a `Broken` text nor any other
    /// loader error can span lines (`tree::tests` pins that for `TreeProblem`), so only a path in
    /// the text can break the line.
    // A directory name with a newline is valid on Unix only; the flattening is still covered there.
    #[cfg(unix)]
    #[test]
    fn a_reason_that_spans_lines_is_flattened_to_one_line() {
        let dir = tempfile::tempdir().unwrap();
        if lookup_git_root(dir.path()).is_some() {
            eprintln!(
                "skipped: the temp dir {} lies inside a git work tree, so it is not a non-repo",
                dir.path().display()
            );
            return;
        }
        let odd = dir.path().join("two\nlines");
        std::fs::create_dir(&odd).unwrap();
        let args = HotViewArgs {
            collection: "l".to_string(),
            project: Some(odd),
            json: false,
        };
        let out = evaluate(&args, dir.path(), today());
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
        assert!(out.stdout.contains("two lines"), "{out:?}");
        assert_eq!(out.stdout.trim_end().lines().count(), 1, "{out:?}");
    }

    const GOOD_HEADER: &str = "hot view: l (docs/boxes/l/l): 1 of 1 hot, 1 live.";

    /// A repo with a ledger `l` holding one entry, and a plain `docs/` folder around it.
    fn repo_with_one_entry() -> Repo {
        let r = Repo::new();
        r.ledger("l");
        r.entry("l", "new", "open", "2026-11-10", "");
        r
    }

    #[test]
    fn a_project_that_is_a_subdirectory_shows_the_view_of_the_repository() {
        let r = repo_with_one_entry();
        // Not the git root and not a collection folder: the root is found above it.
        let docs = r.path().join("docs");
        let args = HotViewArgs {
            collection: "l".to_string(),
            project: Some(docs.clone()),
            json: false,
        };
        let out = evaluate(&args, r.path(), today());
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.starts_with(GOOD_HEADER), "{out:?}");

        // No `--project`: the same view from a current directory below the root.
        let args = HotViewArgs {
            collection: "l".to_string(),
            project: None,
            json: false,
        };
        let out = evaluate(&args, &docs, today());
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.starts_with(GOOD_HEADER), "{out:?}");
    }

    #[test]
    fn a_relative_project_is_taken_from_cwd_not_from_the_process_directory() {
        let r = repo_with_one_entry();
        let args = HotViewArgs {
            collection: "l".to_string(),
            project: Some(PathBuf::from("docs")),
            json: false,
        };
        let out = evaluate(&args, r.path(), today());
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.starts_with(GOOD_HEADER), "{out:?}");
    }
}
