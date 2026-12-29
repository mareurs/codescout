//! `codescout anchor-gate --staged` — warn a commit that removes code a live spec or plan is
//! anchored at. `--commit <rev>` judges a commit already made, against its first parent: the same
//! rule, replayed over history.
//!
//! A document under `docs/superpowers/specs` or `plans` may carry anchors (`codescout anchors`).
//! A commit that deletes, moves or renames the target of a live document's anchor leaves the
//! document resting on code that is gone. The gate says so, once per document and target. It
//! never refuses: exit `0` no warning, `1` warnings, `2` it cannot ask (`NOT CHECKED — <reason>`).
//!
//! Git only: staged paths from `git diff --cached`, documents that carry the key from
//! `git grep --cached`, text from `git show HEAD:<p>` and `git show :<p>`. With `--commit <rev>`
//! the sides are `<rev>^` and `<rev>`. It reads no working
//! tree file and compiles nothing. It reads only the staged files some live anchor names, so its
//! cost does not grow with the size of the commit. It never compares hashes: a target that can
//! be cut at `HEAD` and cannot be cut in the index is gone; a body change is not a warning.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use clap::Args;
use serde_json::json;

use super::key_gate::{git_raw, git_stdout};
use crate::librarian::current_project::lookup_git_root;
use crate::librarian::lifecycle::anchor::document::{in_scope, read_doc_anchors, DOC_ROOTS};
use crate::librarian::lifecycle::anchor::{target_text, Anchor, AnchorError};

#[derive(Debug, Args)]
pub struct AnchorGateArgs {
    /// Project root override (defaults to cwd). The git root at or above it is checked. An
    /// inherited absolute `GIT_INDEX_FILE` still applies to every git call.
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// Judge the staged index against `HEAD` (what a commit would remove).
    #[arg(long, conflicts_with = "commit")]
    pub staged: bool,
    /// Judge a commit already made, against its first parent (what it removed). One of `--staged`
    /// and `--commit` is required.
    #[arg(long, value_name = "REV")]
    pub commit: Option<String>,
    /// Emit one JSON object on stdout instead of text.
    #[arg(long)]
    pub json: bool,
}

/// What a run decided and what it prints. [`run`] prints it and exits with `code`.
#[derive(Debug)]
pub struct Outcome {
    /// `0` no warning, `1` warnings, `2` it cannot ask.
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

struct Warning {
    doc: String,
    target: String,
    why: String,
}

fn not_checked(reason: &str) -> Outcome {
    Outcome {
        code: 2,
        stdout: format!("NOT CHECKED — {reason}\n"),
        stderr: String::new(),
    }
}

/// What the gate judges: the staged index against `HEAD`, or a commit already made against its
/// first parent. It names the git objects each side is read from.
enum Judged {
    Staged,
    Commit(String),
}

impl Judged {
    /// The revision of the tree before the change.
    fn before(&self) -> String {
        match self {
            Judged::Staged => "HEAD".to_string(),
            Judged::Commit(rev) => format!("{rev}^"),
        }
    }

    /// `git show` spec of `path` before the change.
    fn before_spec(&self, path: &str) -> String {
        format!("{}:{path}", self.before())
    }

    /// `git show` spec of `path` after the change: the index, or the commit.
    fn after_spec(&self, path: &str) -> String {
        match self {
            Judged::Staged => format!(":{path}"),
            Judged::Commit(rev) => format!("{rev}:{path}"),
        }
    }
}

pub fn evaluate(args: &AnchorGateArgs, cwd: &Path) -> Outcome {
    let judged = match (&args.commit, args.staged) {
        (Some(rev), _) => Judged::Commit(rev.clone()),
        (None, true) => Judged::Staged,
        (None, false) => return not_checked(
            "anchor-gate judges a commit; pass --staged, or --commit <rev> for one already made",
        ),
    };
    match check(args, &judged, cwd) {
        Ok(out) => out,
        Err(e) => not_checked(&format!("{e:#}")),
    }
}

fn check(args: &AnchorGateArgs, judged: &Judged, cwd: &Path) -> Result<Outcome> {
    let start = args.project.clone().unwrap_or_else(|| cwd.to_path_buf());
    let start = std::fs::canonicalize(&start)
        .with_context(|| format!("cannot resolve {}", start.display()))?;
    let root = lookup_git_root(&start)
        .ok_or_else(|| anyhow!("{} is not inside a git repository", start.display()))?;

    let mut notes: Vec<String> = Vec::new();
    let mut warnings: Vec<Warning> = Vec::new();
    let mut read: BTreeSet<String> = BTreeSet::new();

    if let Judged::Commit(rev) = judged {
        if rev.starts_with('-') {
            return Err(anyhow!("`{rev}` is not a revision; give a commit"));
        }
        let known = git_raw(
            &root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{rev}^{{commit}}"),
            ],
        )?;
        if !known.status.success() {
            return Err(anyhow!("`{rev}` is not a commit of this repository"));
        }
    }
    // An unborn branch has no HEAD, and a root commit has no parent: nothing it holds can be
    // removed by this commit. Git says so with exit 1; any other failure is a repository it
    // cannot read, which is not that.
    let head = git_raw(
        &root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{}^{{commit}}", judged.before()),
        ],
    )?;
    let has_head = match head.status.code() {
        Some(0) => true,
        Some(1) => false,
        _ => {
            return Err(anyhow!(
                "git cannot read HEAD: {}",
                String::from_utf8_lossy(&head.stderr).trim()
            ))
        }
    };
    if has_head {
        let staged = staged_paths(&root, judged)?;
        if !staged.is_empty() {
            let docs = live_anchored_documents(&root, &staged, judged)?;
            // One cut of one file serves every anchor that names it.
            let mut files: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
            for (doc, anchors) in &docs {
                for a in anchors {
                    let path = a.target.path().to_string();
                    let (head, index) = files.entry(path.clone()).or_insert_with(|| {
                        read.insert(path.clone());
                        (
                            show(&root, &judged.before_spec(&path)),
                            show(&root, &judged.after_spec(&path)),
                        )
                    });
                    judge(
                        doc,
                        a,
                        head.as_deref(),
                        index.as_deref(),
                        &mut warnings,
                        &mut notes,
                    );
                }
            }
        }
    }
    warnings.sort_by(|a, b| (&a.doc, &a.target).cmp(&(&b.doc, &b.target)));

    let code = i32::from(!warnings.is_empty());
    let stdout = if args.json {
        let w: Vec<_> = warnings
            .iter()
            .map(|w| json!({"doc": w.doc, "target": w.target, "why": w.why}))
            .collect();
        let read: Vec<&String> = read.iter().collect();
        format!("{}\n", json!({"warnings": w, "notes": notes, "read": read}))
    } else if warnings.is_empty() {
        "anchor-gate: OK — no live document rests on code this commit removes\n".to_string()
    } else {
        warnings.iter().map(warning_line).collect()
    };
    let stderr = if args.json {
        String::new()
    } else {
        notes.iter().map(|n| format!("{n}\n")).collect()
    };
    Ok(Outcome {
        code,
        stdout,
        stderr,
    })
}

/// The one line that warns of `w`.
fn warning_line(w: &Warning) -> String {
    format!(
        "anchor-gate: {doc} rests on {target}, which this commit removes ({why}). \
         Amend the document to match; after this commit: codescout anchors {doc} \
         --anchor <new targets>.\n",
        doc = w.doc,
        target = w.target,
        why = w.why
    )
}

/// Every path the change names: a modified or deleted path, both sides of a rename, the new
/// path of a copy.
fn staged_paths(root: &Path, judged: &Judged) -> Result<BTreeSet<String>> {
    let raw = match judged {
        Judged::Staged => git_stdout(
            root,
            &["diff", "--cached", "--name-status", "-M", "-z", "HEAD"],
        )?,
        Judged::Commit(rev) => git_stdout(
            root,
            &["diff", "--name-status", "-M", "-z", &judged.before(), rev],
        )?,
    };
    let mut out = BTreeSet::new();
    let mut fields = raw
        .split(|b| *b == 0)
        .filter(|f| !f.is_empty())
        .map(|f| String::from_utf8_lossy(f).into_owned());
    while let Some(status) = fields.next() {
        let paths = if status.starts_with(['R', 'C']) { 2 } else { 1 };
        for _ in 0..paths {
            if let Some(p) = fields.next() {
                out.insert(p);
            }
        }
    }
    Ok(out)
}

/// The in-scope, live documents of the index that hold an anchor whose file is in `staged`, each
/// with those anchors. Only documents that carry an `anchors:` key are read.
fn live_anchored_documents(
    root: &Path,
    staged: &BTreeSet<String>,
    judged: &Judged,
) -> Result<Vec<(String, Vec<Anchor>)>> {
    let tree = match judged {
        Judged::Staged => "--cached",
        Judged::Commit(rev) => rev.as_str(),
    };
    // The revision (or `--cached`) follows the pattern: `git grep -e <pattern> <tree> -- <paths>`.
    let mut args = vec!["grep", "-l", "-z", "-e", "^anchors:", tree, "--"];
    args.extend(DOC_ROOTS);
    let out = git_raw(root, &args)?;
    // `git grep` exits 1 when nothing matches.
    if !out.status.success() && out.status.code() != Some(1) {
        return Err(anyhow!(
            "`git grep` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let mut docs = Vec::new();
    for path in out.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()) {
        let Ok(path) = std::str::from_utf8(path) else {
            continue;
        };
        // `git grep <rev>` names a hit `<rev>:<path>`; `--cached` names the bare path.
        let path = match judged {
            Judged::Commit(rev) => path.strip_prefix(&format!("{rev}:")).unwrap_or(path),
            Judged::Staged => path,
        };
        if !in_scope(path) {
            continue;
        }
        let Some(text) = show(root, &judged.after_spec(path)) else {
            continue;
        };
        let doc = read_doc_anchors(&text);
        if !doc.live {
            continue;
        }
        let hit: Vec<Anchor> = doc
            .anchors
            .into_iter()
            .filter(|a| staged.contains(a.target.path()))
            .collect();
        if !hit.is_empty() {
            docs.push((path.to_string(), hit));
        }
    }
    Ok(docs)
}

/// The text of `<rev>:<path>` (`HEAD:p` or `:p` for the index); `None` when git has no such blob.
fn show(root: &Path, spec: &str) -> Option<String> {
    let out = git_raw(root, &["show", spec]).ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Judge one anchor: a target that cuts at `HEAD` and not in the index is gone.
fn judge(
    doc: &str,
    anchor: &Anchor,
    head: Option<&str>,
    index: Option<&str>,
    warnings: &mut Vec<Warning>,
    notes: &mut Vec<String>,
) {
    let target = &anchor.target;
    let Some(head) = head else {
        return; // already gone before this commit
    };
    let cannot_judge = |notes: &mut Vec<String>| {
        notes.push(format!("anchor-gate: note: cannot judge {target}"));
    };
    match target_text(head, target) {
        Ok(_) => {}
        Err(AnchorError::NoGrammar { .. } | AnchorError::Unparsable { .. }) => {
            return cannot_judge(notes);
        }
        Err(_) => return, // not cut at HEAD: already gone, or ambiguous; no verdict
    }
    let why = match index {
        None => "the file is deleted or moved",
        Some(index) => match target_text(index, target) {
            Ok(_) => return,
            Err(AnchorError::SymbolNotFound { .. }) => "the symbol is removed or renamed",
            Err(AnchorError::HeadingNotFound { .. }) => "the heading is removed or renamed",
            Err(AnchorError::SegmentNotFound { .. }) => "the segment is removed or renamed",
            Err(AnchorError::NoGrammar { .. } | AnchorError::Unparsable { .. }) => {
                return cannot_judge(notes);
            }
            Err(_) => return,
        },
    };
    warnings.push(Warning {
        doc: doc.to_string(),
        target: target.to_string(),
        why: why.to_string(),
    });
}

pub async fn run(args: AnchorGateArgs) -> anyhow::Result<()> {
    use std::io::Write;

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let out = evaluate(&args, &cwd);
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(out.stdout.as_bytes());
    let _ = stdout.flush();
    eprint!("{}", out.stderr);
    if out.code != 0 {
        std::process::exit(out.code);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::anchors::{evaluate as anchors_evaluate, AnchorsArgs};
    use std::process::Command;

    const SPEC: &str = "docs/superpowers/specs/s.md";
    const A_RS: &str = "fn f() {\n    let x = 1;\n}\n\nfn g() {\n    let y = 1;\n}\n";

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn commit_all(dir: &Path, msg: &str) {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", msg]);
    }

    /// A repo with `src/a.rs` (`fn f`, `fn g`) and a spec of `status` anchored at `src/a.rs#f`,
    /// all committed.
    fn repo(status: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        write(dir.path(), "src/a.rs", A_RS);
        write(
            dir.path(),
            SPEC,
            &format!("---\nkind: spec\nstatus: {status}\ntitle: S\n---\n\n# S\n"),
        );
        commit_all(dir.path(), "init");
        let a = AnchorsArgs {
            doc: PathBuf::from(SPEC),
            anchors: vec!["src/a.rs#f".into()],
            drop_targets: Vec::new(),
            reaffirm: false,
            project: None,
            json: false,
        };
        let out = anchors_evaluate(&a, dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        commit_all(dir.path(), "anchor");
        dir
    }

    fn gate(dir: &Path) -> Outcome {
        evaluate(
            &AnchorGateArgs {
                project: None,
                staged: true,
                commit: None,
                json: false,
            },
            dir,
        )
    }

    fn stage(dir: &Path, rel: &str, text: &str) {
        write(dir, rel, text);
        git(dir, &["add", "--", rel]);
    }

    #[test]
    fn removing_an_anchored_function_warns_and_names_the_spec() {
        let dir = repo("draft");
        stage(dir.path(), "src/a.rs", "fn g() {\n    let y = 1;\n}\n");
        let out = gate(dir.path());
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert!(
            out.stdout.contains(SPEC) && out.stdout.contains("src/a.rs#f"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn renaming_an_anchored_function_warns() {
        let dir = repo("draft");
        stage(dir.path(), "src/a.rs", &A_RS.replace("fn f()", "fn f2()"));
        assert_eq!(gate(dir.path()).code, 1);
    }

    #[test]
    fn changing_the_body_of_an_anchored_function_is_silent() {
        let dir = repo("draft");
        stage(
            dir.path(),
            "src/a.rs",
            &A_RS.replace("let x = 1", "let x = 2"),
        );
        let out = gate(dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stdout.contains("anchor-gate: OK"), "{}", out.stdout);
    }

    #[test]
    fn removing_another_function_in_the_same_file_is_silent() {
        let dir = repo("draft");
        stage(dir.path(), "src/a.rs", "fn f() {\n    let x = 1;\n}\n");
        assert_eq!(gate(dir.path()).code, 0);
    }

    #[test]
    fn deleting_or_moving_the_anchored_file_warns() {
        let dir = repo("draft");
        git(dir.path(), &["mv", "src/a.rs", "src/b.rs"]);
        let out = gate(dir.path());
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert!(out.stdout.contains("src/a.rs#f"), "{}", out.stdout);
    }

    #[test]
    fn an_ended_spec_is_silent() {
        let dir = repo("archived");
        stage(dir.path(), "src/a.rs", "fn g() {\n    let y = 1;\n}\n");
        assert_eq!(gate(dir.path()).code, 0);
    }

    #[test]
    fn a_target_already_gone_at_head_is_silent() {
        let dir = repo("draft");
        write(dir.path(), "src/a.rs", "fn g() {\n    let y = 1;\n}\n");
        commit_all(dir.path(), "remove f");
        stage(dir.path(), "src/a.rs", "fn g() {\n    let y = 2;\n}\n");
        assert_eq!(gate(dir.path()).code, 0);
    }

    #[test]
    fn removing_or_renaming_an_anchored_segment_warns_and_names_the_segment() {
        let dir = repo("draft");
        let hash = "0".repeat(64);
        let seg = "<!-- @seg a -->\nA\n<!-- @seg b -->\nB\n";
        write(dir.path(), "docs/guide.md", seg);
        write(
            dir.path(),
            "docs/superpowers/plans/p.md",
            &format!("---\nanchors:\n- docs/guide.md#@a sha256:{hash}\n---\n\n# P\n"),
        );
        commit_all(dir.path(), "guide and plan");
        // Editing the segment's body is silent; renaming it is the removal the gate names.
        stage(dir.path(), "docs/guide.md", &seg.replace("A\n", "A2\n"));
        assert_eq!(gate(dir.path()).code, 0);
        stage(dir.path(), "docs/guide.md", &seg.replace("seg a", "seg c"));
        let out = gate(dir.path());
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert!(
            out.stdout.contains("docs/guide.md#@a")
                && out.stdout.contains("the segment is removed or renamed"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn a_file_with_no_grammar_is_noted_not_warned() {
        let dir = repo("draft");
        let hash = "0".repeat(64);
        write(dir.path(), "data.xyz", "k = 1\n");
        write(
            dir.path(),
            "docs/superpowers/plans/p.md",
            &format!("---\nanchors:\n- data.xyz#k sha256:{hash}\n---\n\n# P\n"),
        );
        commit_all(dir.path(), "data and plan");
        stage(dir.path(), "data.xyz", "k = 2\n");
        let out = gate(dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stderr.contains("cannot judge"), "{}", out.stderr);
    }

    #[test]
    fn a_file_an_anchor_names_but_the_commit_leaves_alone_is_never_read() {
        let dir = repo("draft");
        write(dir.path(), "src/b.rs", "fn h() {}\n");
        let hash = "0".repeat(64);
        write(
            dir.path(),
            "docs/superpowers/plans/p.md",
            &format!("---\nanchors:\n- src/b.rs#h sha256:{hash}\n---\n\n# P\n"),
        );
        commit_all(dir.path(), "b and plan");
        stage(
            dir.path(),
            "src/a.rs",
            &A_RS.replace("let x = 1", "let x = 2"),
        );
        let out = evaluate(
            &AnchorGateArgs {
                project: None,
                staged: true,
                commit: None,
                json: true,
            },
            dir.path(),
        );
        assert_eq!(out.code, 0, "{}", out.stdout);
        let v: serde_json::Value = serde_json::from_str(out.stdout.trim()).unwrap();
        assert_eq!(v["read"], serde_json::json!(["src/a.rs"]));
    }

    #[test]
    fn a_staged_file_no_anchor_names_is_never_read() {
        let dir = repo("draft");
        for i in 0..50 {
            stage(dir.path(), &format!("other/{i}.txt"), "x\n");
        }
        stage(
            dir.path(),
            "src/a.rs",
            &A_RS.replace("let x = 1", "let x = 2"),
        );
        let out = evaluate(
            &AnchorGateArgs {
                project: None,
                staged: true,
                commit: None,
                json: true,
            },
            dir.path(),
        );
        assert_eq!(out.code, 0, "{}", out.stdout);
        let v: serde_json::Value = serde_json::from_str(out.stdout.trim()).unwrap();
        assert_eq!(v["read"], serde_json::json!(["src/a.rs"]));
    }

    #[test]
    fn a_warning_for_the_longest_realistic_names_stays_within_four_hundred_bytes() {
        let w = Warning {
            doc: "docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md"
                .into(),
            target: "src/librarian/lifecycle/layout.rs#Lifecycle".into(),
            why: "the symbol is removed or renamed".into(),
        };
        let line = warning_line(&w);
        assert!(line.len() <= 400, "{} bytes: {line}", line.len());
        assert!(line.contains(&w.doc) && line.contains(&w.target), "{line}");
    }

    #[test]
    fn an_unborn_branch_is_checked_and_clean() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        stage(dir.path(), "src/a.rs", A_RS);
        let out = gate(dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stdout.contains("OK"), "{}", out.stdout);
    }

    #[test]
    fn a_head_git_cannot_read_is_not_checked_not_an_unborn_branch() {
        let dir = repo("draft");
        std::fs::write(dir.path().join(".git/HEAD"), "garbage\n").unwrap();
        let out = gate(dir.path());
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.starts_with("NOT CHECKED — "), "{}", out.stdout);
    }

    #[test]
    fn the_staged_paths_name_both_sides_of_a_rename_and_every_other_entry() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        for (f, body) in [
            ("a.rs", "fn a() {}\n"),
            (
                "b.rs",
                "fn b() { /* a body long enough to be a rename */ }\n",
            ),
            ("c.rs", "fn c() {}\n"),
        ] {
            write(dir.path(), f, body);
        }
        commit_all(dir.path(), "init");
        git(dir.path(), &["mv", "b.rs", "d.rs"]);
        stage(dir.path(), "a.rs", "fn a() { 1 }\n");
        git(dir.path(), &["rm", "-q", "c.rs"]);
        let paths = staged_paths(dir.path(), &Judged::Staged).unwrap();
        let got: Vec<&str> = paths.iter().map(String::as_str).collect();
        assert_eq!(got, ["a.rs", "b.rs", "c.rs", "d.rs"]);
    }

    fn replay(dir: &Path, rev: &str) -> Outcome {
        evaluate(
            &AnchorGateArgs {
                project: None,
                staged: false,
                commit: Some(rev.to_string()),
                json: false,
            },
            dir,
        )
    }

    #[test]
    fn a_replayed_commit_that_removed_an_anchored_function_warns() {
        let dir = repo("draft");
        write(dir.path(), "src/a.rs", "fn g() {\n    let y = 1;\n}\n");
        commit_all(dir.path(), "remove f");
        let out = replay(dir.path(), "HEAD");
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert!(
            out.stdout.contains(SPEC) && out.stdout.contains("src/a.rs#f"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn a_replayed_commit_that_only_changed_a_body_is_silent() {
        let dir = repo("draft");
        write(
            dir.path(),
            "src/a.rs",
            &A_RS.replace("let x = 1", "let x = 2"),
        );
        commit_all(dir.path(), "change f");
        let out = replay(dir.path(), "HEAD");
        assert_eq!(out.code, 0, "{}", out.stdout);
    }

    #[test]
    fn a_replay_judges_the_named_commit_not_the_head_or_the_index() {
        let dir = repo("draft");
        write(dir.path(), "src/a.rs", "fn g() {\n    let y = 1;\n}\n");
        commit_all(dir.path(), "remove f");
        let removed = String::from_utf8(
            Command::new("git")
                .args(["-C"])
                .arg(dir.path())
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap();
        write(dir.path(), "src/a.rs", A_RS);
        commit_all(dir.path(), "put f back");
        stage(dir.path(), "src/b.rs", "fn unrelated() {}\n");
        let out = replay(dir.path(), removed.trim());
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert_eq!(
            replay(dir.path(), "HEAD").code,
            0,
            "the commit that put it back"
        );
    }

    #[test]
    fn a_replayed_commit_that_ended_the_spec_is_silent() {
        let dir = repo("draft");
        write(dir.path(), "src/a.rs", "fn g() {\n    let y = 1;\n}\n");
        let ended = std::fs::read_to_string(dir.path().join(SPEC))
            .unwrap()
            .replace("status: draft", "status: archived");
        write(dir.path(), SPEC, &ended);
        commit_all(dir.path(), "remove f and archive the spec");
        assert_eq!(replay(dir.path(), "HEAD").code, 0);
    }

    #[test]
    fn a_replayed_root_commit_is_clean() {
        let dir = repo("draft");
        let out = replay(dir.path(), "HEAD~1");
        assert_eq!(out.code, 0, "{}", out.stdout);
    }

    #[test]
    fn an_unknown_revision_or_an_option_is_not_checked() {
        let dir = repo("draft");
        for rev in ["no-such-revision", "--output=x"] {
            let out = replay(dir.path(), rev);
            assert_eq!(out.code, 2, "{rev}: {}", out.stdout);
            assert!(out.stdout.starts_with("NOT CHECKED — "), "{}", out.stdout);
        }
    }

    #[test]
    fn without_staged_the_gate_says_it_judges_a_commit() {
        let dir = repo("draft");
        let out = evaluate(
            &AnchorGateArgs {
                project: None,
                staged: false,
                commit: None,
                json: false,
            },
            dir.path(),
        );
        assert_eq!(out.code, 2);
        assert!(out.stdout.starts_with("NOT CHECKED — "), "{}", out.stdout);
    }

    #[test]
    fn removing_a_top_level_symbol_warns_even_when_a_nested_method_has_the_same_name() {
        let dir = repo("draft");
        write(
            dir.path(),
            "src/a.rs",
            "fn f() {\n    let x = 1;\n}\n\nstruct S;\nimpl S {\n    fn f() {}\n}\n",
        );
        commit_all(dir.path(), "add impl S with method f");

        // Now delete top-level `fn f()`, leaving only `S/f`. The gate MUST warn that `src/a.rs#f`
        // was removed rather than silently rebinding it to `S/f`.
        write(
            dir.path(),
            "src/a.rs",
            "struct S;\nimpl S {\n    fn f() {}\n}\n",
        );
        git(dir.path(), &["add", "src/a.rs"]);
        let out = evaluate(
            &AnchorGateArgs {
                project: None,
                staged: true,
                commit: None,
                json: false,
            },
            dir.path(),
        );
        assert_eq!(out.code, 1, "{}", out.stdout);
        assert!(
            out.stdout.contains("src/a.rs#f")
                && out.stdout.contains("the symbol is removed or renamed"),
            "{}",
            out.stdout
        );
    }
}
